"""K2's solver-agent benchmark as files (renderer/shell/k2_reference): the tasks, their reference scripts, what may leak,
and the spending guard. No model, no window, no network. Standard library only.
"""
import ast
import copy
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path.insert(0, str(FOLDER))

import check  # noqa: E402
import spend  # noqa: E402

TASKS, SCRIPTS = check.load_all()
TABLE = check.Table()
BY_ID = {script["id"]: script for script in SCRIPTS}
PUBLIC_FILES = ("tasks.json", "packet.md", "solver_prompt.md")


def text(name):
    return (FOLDER / name).read_text(encoding="utf-8")


def step(script, name):
    return next(row for row in script["steps"] if row["id"] == name)


def broken(script_id, change):
    """The errors of all files after `change` has edited a copy of one script."""
    script = copy.deepcopy(BY_ID[script_id])
    change(script)
    return check.check_all(TASKS, [script if row["id"] == script_id else row for row in SCRIPTS], TABLE)


def appended(name, command, state, moves, arguments=None, **fields):
    """An edit that adds one completed step to a script."""
    def change(script):
        layout = script["steps"][-1]["expect"]["layout"]
        script["steps"].append({"id": name, "command": command, "mark": "ok", "arguments": arguments or {"hint": {"program": "hint"}},
                                "expect": {"outcome": "done", "state": state, "moves": moves, "layout": layout, "check": ["x"]},
                                **fields})
    return change


class Files(unittest.TestCase):
    def test_the_files_pass_their_own_check(self):
        self.assertEqual(check.check_all(TASKS, SCRIPTS, TABLE), [])
        self.assertEqual(check.check_leaks(TASKS, SCRIPTS), [])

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
        self.assertEqual(drafts, {"setup.search", "setup.row.use", "jumble.cap.name", "jumble.repair.focus", "jumble.repair.stage",
                                  "view.committed"})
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

        def argument(name, **arguments):
            return lambda script: step(script, name)["arguments"].update(arguments)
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
        self.refuses("B4", lambda script: step(script, "5").pop("answer"), "confirm gate")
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
        def argument(name, **arguments):
            return lambda script: step(script, name)["arguments"].update(arguments)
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

        def argument(name, **arguments):
            return lambda script: step(script, name)["arguments"].update(arguments)
        self.refuses("B8", second_cap, "B8 other: the brief of M8 does not say 'cap 86'")
        self.refuses("B8", value("cap", 86), "does not say 'cap 86'")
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
        self.refuses("B4", execute("6g", "4a.preview", "4b", "6a", "6b", "6c"), "4a.preview is dead: a newer preview replaced it")
        self.refuses("B1", refused_first, "B1 step 5: preview: 4.preview is dead: its use was refused")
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
        self.refuses("B2", appended("18", "session.redo", "a", ["a", "b"], to="a"), "only a rollback and a partial undo name an entry")

        def there_and_back(script):
            appended("18", "session.rollback", "ab", ["b", None], to="b")(script)
            appended("19", "session.rollback", "a", ["a", "b"], to="a")(script)
            appended("20", "session.rollback", "S", [None, "a"], to=None)(script)
        self.assertEqual(broken("B2", there_and_back), [])

    def test_a_partial_undo_steps_back_inside_the_head(self):
        def partly(script_id, steps, state, entry, **to):
            """A script cut to `steps`, and then a partial undo that keeps the first move of `entry`."""
            def change(script):
                script["operands"] |= {"kept": {"type": "Nat", "given_by": "script", "value": 1},
                                       "entry": {"type": "JournalEntry", "given_by": "script", "value": "the entry"}}
                script["steps"] = [row for row in script["steps"] if row["id"] in steps]
                script["must_fail"] = []
                arguments = {"entry": entry, "move": {"operand": "kept"}}
                appended("18", "session.undo.partial", state, ["part", None], arguments, **to)(script)
            return broken(script_id, change)
        turn, chosen = {"from": "1.entry"}, {"operand": "entry"}
        self.assertEqual(partly("B2", ("0", "1"), "a part", turn, to="a"), [])
        for found, words in ((partly("B2", ("0", "1"), "a part", turn), "a partial undo names the entry it goes back into"),
                             (partly("B2", ("0", "1"), "a part", turn, to="S"), "the head is 'a' and not 'S'"),
                             (partly("B11", ("0",), "h2 and a part", chosen, to="entry 3"), "it takes back a prepared action (G3)"),
                             (partly("B1", ("0", "1", "2a", "2b", "3"), "d0", chosen, to="draft"), "'draft' made no move")):
            self.assertTrue(any(words in error for error in found), found)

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
        # The pinned menu has the items 0 to 59, and item 0 is the identity, which the program refuses as a turn.
        for script, name, ty in (("B7", "J1.letter", "PinnedMenuLetter"), ("B1", "T1.rotation", "ExactRotationRef")):
            for value, right in ((60, False), (59, True), (1, True), (0, False), (-1, False), (True, False)):
                errors = broken(script, lambda copied, value=value: copied["operands"][name].update(value=value))
                self.assertEqual(any(f"{value!r} is not a {ty}" in error for error in errors), not right, (name, value, errors))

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

    def test_a_note_cites_the_test_that_shows_it(self):
        # filter_apply.rs runs structure.layer a second time; no saved filter is in it.
        rust = (ROOT / "rust" / "c600-command" / "tests" / "filter_apply.rs").read_text(encoding="utf-8")
        self.assertNotIn("filter.save", rust)
        citing = [row["command"] for row in BY_ID["B5"]["steps"] if "filter_apply.rs" in row.get("note", "")]
        self.assertEqual(citing, ["structure.layer"])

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
                if spec["given_by"] == "script" and spec["value"] is not None:
                    field, value = name.rsplit(".", 1)[-1], spec["value"]
                    for form in (f"{field} {value}" if isinstance(value, int) else str(value), json.dumps({field: value}, indent=1)):
                        found = check.leaks(script, form.replace("\\n", "\n").replace('\\"', '"'))
                        self.assertIn(f"{script['id']} {name}", found)
                    planted += 1
        self.assertGreaterEqual(planted, 20)
        self.assertEqual(check.leaks(BY_ID["B8"], "take the last row"), ["B8 pick"])

    def test_a_solution_in_ordinary_wording_is_found(self):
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
        for words in ("Take the final row", "use the last repair", "the bottom row"):
            self.assertEqual(check.leaks(BY_ID["B8"], words), ["B8 pick"], words)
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

    def test_the_prompt_is_one_marked_text_with_three_gaps(self):
        prompt = re.search(r"<!-- prompt:start -->\n(.+?)\n<!-- prompt:end -->", text("solver_prompt.md"), re.S)[1]
        self.assertEqual(re.findall(r"\{[^}]*\}", prompt), ["{brief}", "{cards of your level}", "{n}"])
        self.assertTrue(prompt.startswith("You are using a desktop program for a twisty puzzle. Your goal: {brief}."))
        self.assertTrue(prompt.endswith("use `finish` and state what you see."))
        reminder = re.search(r"<!-- reminder:start -->\n(.+?)\n<!-- reminder:end -->", text("solver_prompt.md"), re.S)[1]
        self.assertEqual(reminder, "Use `act` or `finish`.")

    def test_the_longest_times_are_the_sum_of_the_limits(self):
        self.assertEqual(sum(task["limits"]["minutes"] for task in TASKS["tasks"]), 5 * 60 + 20)
        self.assertIn("| 5 h 20 min | 5 h 20 min | 10 h 40 min |", text("packet.md"))


def usage(new=0, written=0, read=0, output=0, hour=0):
    """A returned usage: `written` tokens to the five-minute cache and `hour` tokens to the one-hour cache."""
    return {"input_tokens": new, "cache_creation_input_tokens": written + hour, "cache_read_input_tokens": read,
            "output_tokens": output, "cache_creation": {"ephemeral_5m_input_tokens": written, "ephemeral_1h_input_tokens": hour}}


class Spending(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = Path(self.tmp.name) / "ledger.jsonl"
        self.old, spend.LEDGER = spend.LEDGER, self.path
        self.ledger = spend.Ledger()
        self.ledger.create()

    def tearDown(self):
        spend.LEDGER = self.old
        self.tmp.cleanup()

    def fill(self, units=19):
        """Settles `units` requests of exactly USD 5 each."""
        for n in range(units):
            name = self.ledger.reserve(f"fill/M3/{n + 1}", spend.MODEL, 925_000)
            self.ledger.settle(name, usage(written=800_000, hour=125_000))

    def child(self, body):
        """A process of its own that works on this test's ledger."""
        head = f"import os, sys, time\nsys.path.insert(0, {str(FOLDER)!r})\nimport spend\nfrom pathlib import Path\n" \
               f"spend.LEDGER = Path({str(self.path)!r})\n"
        return subprocess.Popen([sys.executable, "-B", "-c", head + body], stdout=subprocess.PIPE, text=True)

    def test_the_planned_cases(self):
        cases = {name: (spend.planned("M3", times, cached), spend.planned("M6", times, cached))
                 for name, times, cached in spend.CASES}
        self.assertEqual({name: tuple(f"{value:.2f}" for value in (*pair, sum(pair))) for name, pair in cases.items()},
                         {"expected": ("2.22", "1.20", "3.42"), "twice the tokens": ("4.30", "2.29", "6.58"),
                          "three times": ("6.37", "3.38", "9.74"), "the cache never hits": ("13.55", "4.68", "18.23")})
        self.assertEqual([f"{7 * sum(cases[name]):.1f}" for name in ("expected", "twice the tokens", "three times")],
                         ["23.9", "46.1", "68.2"])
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

    def test_the_caps_are_the_texts(self):
        self.assertEqual((spend.CAP, spend.UNIT_CAPS, spend.OUTPUT_LIMIT),
                         (100 * spend.USD, {"M3": 8 * spend.USD, "M6": 4 * spend.USD}, 16_000))
        self.assertEqual(7 * sum(spend.UNIT_CAPS.values()), 84 * spend.USD)
        # The reservation is (prompt x 8 + output limit x 20) / 1,000,000 dollars: 8 is the one-hour cache write.
        self.assertEqual(spend.worst_case(110_000, 16_000, spend.MODEL), 1_200_000_000)

    def test_one_hour_cache_writes_cannot_pass_the_cap(self):
        self.fill()  # USD 95 are settled. 800,000 tokens cost USD 4 as five-minute writes and USD 6.40 as one-hour writes.
        with self.assertRaisesRegex(spend.Refused, "under the cap"):
            self.ledger.reserve("run1/M3/1", spend.MODEL, 800_000)
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 585_000)
        done = self.ledger.settle(name, usage(hour=585_000, output=16_000))
        self.assertEqual((done["usd"], done["stop"], self.ledger.status()["left"]), (5, None, 0))

    def test_a_settled_request_costs_what_its_usage_says(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000)
        self.assertEqual(self.ledger.status()["reserved"], 1.12)
        done = self.ledger.settle(name, usage(new=1_000, written=9_000, read=90_000, output=1_000))
        self.assertEqual(done, {"usd": 0.087, "stop": None})
        status = self.ledger.status()
        self.assertEqual((status["settled"], status["reserved"], status["open"]), (0.087, 0, []))
        with self.assertRaises(spend.Refused):
            self.ledger.settle(name, usage())

    def test_one_hour_cache_writes_cost_more(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 10_000)
        self.assertEqual(self.ledger.settle(name, usage(hour=10_000))["usd"], 0.08)
        # A write without its breakdown may have been a one-hour write, so it is booked as one.
        name = self.ledger.reserve("run1/M6/1", spend.MODEL, 10_000)
        self.assertEqual(self.ledger.settle(name, usage(written=10_000) | {"cache_creation": None})["usd"], 0.08)

    def test_a_contradictory_cache_breakdown_stays_reserved(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 800_000)
        five, hour = "ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"
        for total, parts in ((0, {five: 800_000, hour: 0}), (0, {hour: 1}), (800_000, {five: 1, hour: 0}), (10, {five: 5, hour: 4}),
                             (10, {five: 10, hour: 0, "ephemeral_1d_input_tokens": 7}), (10, {five: 10, hour: None}),
                             (10, {five: 11, hour: -1}), (10, {five: 10, hour: 0, "more": {"tokens": 7}}), (10, {}), (10, [10])):
            with self.subTest(total=total, parts=parts), self.assertRaisesRegex(spend.Refused, "stays reserved"):
                self.ledger.settle(name, usage() | {"cache_creation_input_tokens": total, "cache_creation": parts})
        self.assertEqual((self.ledger.status()["open"], self.ledger.status()["settled"]), ([name], 0))
        # An unknown field without a count says nothing about the cost.
        parts = {five: 10, hour: 0, "ephemeral_1d_input_tokens": 0}
        self.assertEqual(self.ledger.settle(name, usage(written=10) | {"cache_creation": parts})["usd"], 0.00005)

    def test_a_changed_price_table_never_reprices_an_open_reservation(self):
        old = spend.PRICES
        self.addCleanup(setattr, spend, "PRICES", old)
        cheaper = {spend.MODEL: {name: rate // 2 for name, rate in old[spend.MODEL].items()}}
        first = self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000)
        spend.PRICES = cheaper
        self.assertEqual(self.ledger.settle(first, usage(written=100_000, output=1_000))["usd"], 0.52)
        spend.PRICES = old
        # Another process with another table: its reservation keeps its rates here, also when this table lacks the model.
        child = self.child(f"spend.PRICES = {cheaper!r}\nprint(spend.Ledger().reserve('run1/M3/2', spend.MODEL, 100_000))\n")
        second = child.communicate(timeout=60)[0].strip()
        self.assertEqual((second, self.ledger.status()["reserved"]), ("r2", 0.56))
        spend.PRICES = {}
        self.assertEqual(self.ledger.settle(second, usage(written=100_000, output=1_000))["usd"], 0.26)

    def test_the_cap_holds_under_concurrent_reservations(self):
        self.fill()  # USD 95 are settled; one more request of USD 4.32 fits, two do not.
        go = Path(self.tmp.name) / "go"
        body = f"while not Path({str(go)!r}).exists(): time.sleep(0.001)\n" \
               "try: print(spend.Ledger().reserve(UNIT, spend.MODEL, 500_000))\n" \
               "except spend.Refused as error: print('refused:', error)\n"
        children = [self.child(f"UNIT = 'run1/M3/{n}'\n" + body) for n in range(1, 5)]
        go.touch()
        said = [child.communicate(timeout=60)[0].strip() for child in children]
        self.assertEqual(sorted(line.split(":")[0] for line in said), ["r20", "refused", "refused", "refused"], said)
        self.assertTrue(all("under the cap" in line for line in said if line.startswith("refused")), said)
        status = self.ledger.status()
        self.assertEqual((status["settled"], status["reserved"]), (95, 4.32))

    def test_the_cap_holds_after_a_crash_between_reservation_and_settlement(self):
        self.fill()
        child = self.child("print(spend.Ledger().reserve('run1/M3/1', spend.MODEL, 500_000), flush=True)\nos._exit(3)\n")
        self.assertEqual((child.communicate(timeout=60)[0].strip(), child.returncode), ("r20", 3))
        again = spend.Ledger()
        self.assertEqual(again.status()["open"], ["r20"])
        with self.assertRaisesRegex(spend.Refused, "under the cap"):
            again.reserve("run1/M3/2", spend.MODEL, 500_000)
        # Once its usage is known the reservation is settled, and only the real cost stays.
        self.assertEqual(again.settle("r20", usage(written=100_000))["usd"], 0.5)
        self.assertEqual(again.reserve("run1/M3/2", spend.MODEL, 500_000), "r21")

    def test_a_process_that_dies_with_the_lock_frees_it(self):
        child = self.child("with spend.locked(spend.LEDGER): os._exit(3)\n")
        child.communicate(timeout=60)
        self.assertEqual(self.ledger.status()["left"], 100)

    def test_a_timed_out_request_stays_reserved(self):
        name = self.ledger.reserve("run1/M6/1", spend.MODEL, 100_000)
        for unknown in (None, {}, usage() | {"output_tokens": None}, usage(new=-1), usage(new=1.5),
                        usage(written=1) | {"cache_creation": {"ephemeral_1h_input_tokens": 2}}):
            with self.assertRaisesRegex(spend.Refused, "stays reserved"):
                self.ledger.settle(name, unknown)
        self.assertEqual((spend.Ledger().status()["open"], spend.Ledger().status()["reserved"]), ([name], 1.12))

    def test_the_unit_caps(self):
        for n in range(3):
            self.ledger.reserve("run1/M6/1", spend.MODEL, 100_000)
        with self.assertRaisesRegex(spend.Refused, "a unit of M6"):  # 4 x 1.12 is more than 4
            self.ledger.reserve("run1/M6/1", spend.MODEL, 100_000)
        self.ledger.reserve("run1/M6/2", spend.MODEL, 100_000)
        for unit in ("run1/M1/1", "run1/M30/1", "M3", "run1/M3/0", "../M3/1"):
            with self.assertRaisesRegex(spend.Refused, "no paid unit"):
                self.ledger.reserve(unit, spend.MODEL, 1_000)

    def test_no_cache_read_from_the_second_request_on_stops_the_unit(self):
        first = self.ledger.reserve("run1/M3/1", spend.MODEL, 12_000)
        self.assertIsNone(self.ledger.settle(first, usage(written=12_000, output=100))["stop"])
        second = self.ledger.reserve("run1/M3/1", spend.MODEL, 14_500)
        self.assertIn("no cache read", self.ledger.settle(second, usage(written=14_500, output=100))["stop"])
        with self.assertRaisesRegex(spend.Refused, "stopped: no cache read"):
            spend.Ledger().reserve("run1/M3/1", spend.MODEL, 17_000)
        self.ledger.reserve("run1/M6/1", spend.MODEL, 12_000)  # another unit goes on

    def test_a_usage_above_its_reservation_is_booked_and_stops_everything(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 10_000)
        done = self.ledger.settle(name, usage(written=20_000, output=100))
        self.assertEqual((done["usd"], done["stop"]), (0.102, "r1 used more than its reservation"))
        with self.assertRaisesRegex(spend.Refused, "used more"):
            self.ledger.reserve("run1/M6/1", spend.MODEL, 1_000)

    def test_an_unknown_model_or_size_is_refused(self):
        with self.assertRaisesRegex(spend.Refused, "no price is known"):
            self.ledger.reserve("run1/M3/1", "claude-opus-9", 1_000)
        for prompt, output in ((0, 16_000), (-1, 16_000), (1.5, 16_000), (True, 16_000), (1_000, 16_001), (1_000, 0)):
            with self.assertRaises(spend.Refused):
                self.ledger.reserve("run1/M3/1", spend.MODEL, prompt, output)
        self.assertEqual(self.ledger.status()["units"], {})

    def test_the_credit_that_is_left_only_makes_it_stricter(self):
        with self.assertRaisesRegex(spend.Refused, "credit that is left"):
            self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="1.11")
        self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="1.12")
        with self.assertRaisesRegex(spend.Refused, "credit that is left"):  # the open one counts too
            self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="2.23")
        self.fill(18)
        self.ledger.reserve("run1/M3/2", spend.MODEL, 925_000)
        with self.assertRaisesRegex(spend.Refused, "under the cap"):
            self.ledger.reserve("run1/M3/3", spend.MODEL, 925_000, credit_left="1000000")

    def test_a_damaged_or_missing_ledger_refuses_everything(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000)
        good = self.path.read_bytes()
        lines = good.splitlines(keepends=True)
        for what, raw in (("cut off", good[:-20]), ("no line end", good[:-1]), ("empty", b""), ("no first line", lines[1]),
                          ("a changed amount", good.replace(b'"nano":1120000000', b'"nano":1120000')),
                          ("another id", good.replace(b'"r1"', b'"r2"')), ("other bytes", b"\xff\xfe\n")):
            with self.subTest(what):
                self.path.write_bytes(raw)
                for call in (lambda: self.ledger.reserve("run1/M3/1", spend.MODEL, 1_000),
                             lambda: self.ledger.settle(name, usage()), self.ledger.status):
                    self.assertRaises(spend.Damaged, call)
                self.assertEqual(self.path.read_bytes(), raw)
        self.path.unlink()
        self.assertRaises(spend.Damaged, self.ledger.status)
        self.path.write_bytes(good)
        self.assertEqual(self.ledger.status()["open"], [name])
        with self.assertRaisesRegex(spend.Refused, "exists already"):
            self.ledger.create()

    def test_the_ledger_has_one_place_that_git_ignores(self):
        self.assertEqual(self.old.parts[-3:], ("work", "k2-runs", "spend-ledger.jsonl"))
        self.assertEqual(self.old, spend.ledger_path())
        self.assertIn("work/", (ROOT / ".gitignore").read_text(encoding="utf-8").splitlines())

    def test_a_ledger_belongs_to_one_checkout_and_its_worktrees(self):
        root = Path(self.tmp.name).resolve()
        for name in ("one", "two", "linked"):
            folder = root / name / "renderer" / "shell" / "k2_reference"
            folder.mkdir(parents=True)
            (folder / "spend.py").write_text(text("spend.py"), encoding="utf-8")
        own = root / "one" / ".git" / "worktrees" / "linked"
        own.mkdir(parents=True)
        (own / "commondir").write_text("../..\n", encoding="utf-8")
        (root / "linked" / ".git").write_text(f"gitdir: {own.as_posix()}\n", encoding="utf-8")
        (root / "two" / ".git").mkdir()

        def run(name, *words):
            """What `spend.py` says to these words in one of the three trees, or to one reservation there."""
            folder = root / name / "renderer" / "shell" / "k2_reference"
            code = "import sys\nsys.path.insert(0, sys.argv[1])\nimport spend\n" \
                   "try: print(spend.Ledger().reserve('run1/M3/1', spend.MODEL, 1_000))\n" \
                   "except spend.Refused as error: print('refused:', error)\n"
            call = [str(folder / "spend.py"), *words] if words else ["-c", code, str(folder)]
            return subprocess.run([sys.executable, "-B", *call], capture_output=True, text=True, timeout=60).stdout.strip()
        ledger = Path("work", "k2-runs", "spend-ledger.jsonl")
        self.assertEqual((run("one", "create"), run("one"), run("linked")), ("the ledger is ready", "r1", "r2"))
        self.assertFalse((root / "linked" / "work").exists())
        self.assertIn("there is no ledger", run("two"))
        # A copied ledger would give the second checkout a cap of its own from there on.
        (root / "two" / ledger).parent.mkdir(parents=True)
        (root / "two" / ledger).write_bytes((root / "one" / ledger).read_bytes())
        for words in ((), ("status",)):
            self.assertIn("made in another checkout", run("two", *words))
        self.assertNotIn(root.name, (root / "one" / ledger).read_text(encoding="utf-8"))

    def test_the_texts_say_what_the_ledger_covers(self):
        packet, module = " ".join(text("packet.md").split()), " ".join(spend.__doc__.split())
        self.assertIn("Paid runs start only from the main checkout", packet)
        self.assertIn("one checkout with its worktrees", packet)
        self.assertIn("one checkout with its worktrees", module)
        self.assertNotIn("one machine", module)


class Imports(unittest.TestCase):
    def test_the_code_reads_no_environment_and_opens_no_connection(self):
        allowed = {"__future__", "argparse", "contextlib", "decimal", "fcntl", "functools", "hashlib", "json", "math", "msvcrt", "os",
                   "pathlib", "re", "sys", "time"}
        for name in ("check.py", "spend.py"):
            tree = ast.parse(text(name))
            found = {alias.name for node in ast.walk(tree) if isinstance(node, ast.Import) for alias in node.names} \
                | {node.module for node in ast.walk(tree) if isinstance(node, ast.ImportFrom)}
            self.assertLessEqual(found, allowed, name)
            used = {node.attr for node in ast.walk(tree) if isinstance(node, ast.Attribute)}
            self.assertFalse(used & {"environ", "getenv", "putenv", "system", "popen", "home", "expanduser", "expandvars"}, name)


if __name__ == "__main__":
    unittest.main()
