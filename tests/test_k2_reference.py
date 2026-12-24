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
    """The errors of a copy of a script after `change` has edited it."""
    script = copy.deepcopy(BY_ID[script_id])
    change(script)
    return check.Script(script, TABLE).check()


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


def usage(new=0, written=0, read=0, output=0, **more):
    return {"input_tokens": new, "cache_creation_input_tokens": written, "cache_read_input_tokens": read, "output_tokens": output,
            **more}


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
            name = self.ledger.reserve(f"fill/M3/{n + 1}", spend.MODEL, 1_000_000)
            self.ledger.settle(name, usage(written=1_000_000))

    def child(self, body):
        """A process of its own that works on this test's ledger."""
        head = f"import os, sys, time\nsys.path.insert(0, {str(FOLDER)!r})\nimport spend\nfrom pathlib import Path\n" \
               f"spend.LEDGER = Path({str(self.path)!r})\n"
        return subprocess.Popen([sys.executable, "-B", "-c", head + body], stdout=subprocess.PIPE, text=True)

    def test_the_formula_gives_the_texts_cases(self):
        cases = {name: (spend.planned("M3", times, cached), spend.planned("M6", times, cached))
                 for name, times, cached in spend.CASES}
        self.assertEqual({name: tuple(f"{value:.2f}" for value in (*pair, sum(pair))) for name, pair in cases.items()},
                         {"expected": ("2.24", "1.20", "3.44"), "twice the tokens": ("4.32", "2.30", "6.62"),
                          "three times": ("6.40", "3.40", "9.80"), "the cache never hits": ("13.84", "4.85", "18.69")})
        self.assertEqual([f"{7 * sum(cases[name]):.1f}" for name in ("expected", "twice the tokens", "three times")],
                         ["24.1", "46.3", "68.6"])
        self.assertEqual(spend.estimate(100, 1, 10, 5), {"write": 110, "read": 0, "output": 5, "usd": 0.00065})

    def test_the_caps_are_the_texts(self):
        self.assertEqual((spend.CAP, spend.UNIT_CAPS, spend.OUTPUT_LIMIT),
                         (100 * spend.USD, {"M3": 8 * spend.USD, "M6": 4 * spend.USD}, 16_000))
        self.assertEqual(7 * sum(spend.UNIT_CAPS.values()), 84 * spend.USD)
        # The reservation is (prompt x 5 + output limit x 20) / 1,000,000 dollars.
        self.assertEqual(spend.worst_case(110_000, 16_000, spend.MODEL), 870_000_000)

    def test_a_settled_request_costs_what_its_usage_says(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000)
        self.assertEqual(self.ledger.status()["reserved"], 0.82)
        done = self.ledger.settle(name, usage(new=1_000, written=9_000, read=90_000, output=1_000))
        self.assertEqual(done, {"usd": 0.087, "stop": None})
        status = self.ledger.status()
        self.assertEqual((status["settled"], status["reserved"], status["open"]), (0.087, 0, []))
        with self.assertRaises(spend.Refused):
            self.ledger.settle(name, usage())

    def test_one_hour_cache_writes_cost_more(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 10_000)
        done = self.ledger.settle(name, usage(written=10_000, cache_creation={"ephemeral_1h_input_tokens": 10_000,
                                                                             "ephemeral_5m_input_tokens": 0}))
        self.assertEqual(done["usd"], 0.08)

    def test_the_cap_holds_under_concurrent_reservations(self):
        self.fill()  # USD 95 are settled; one more request of USD 4.32 fits, two do not.
        go = Path(self.tmp.name) / "go"
        body = f"while not Path({str(go)!r}).exists(): time.sleep(0.001)\n" \
               "try: print(spend.Ledger().reserve(UNIT, spend.MODEL, 800_000))\n" \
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
        child = self.child("print(spend.Ledger().reserve('run1/M3/1', spend.MODEL, 800_000), flush=True)\nos._exit(3)\n")
        self.assertEqual((child.communicate(timeout=60)[0].strip(), child.returncode), ("r20", 3))
        again = spend.Ledger()
        self.assertEqual(again.status()["open"], ["r20"])
        with self.assertRaisesRegex(spend.Refused, "under the cap"):
            again.reserve("run1/M3/2", spend.MODEL, 800_000)
        # Once its usage is known the reservation is settled, and only the real cost stays.
        self.assertEqual(again.settle("r20", usage(written=100_000))["usd"], 0.5)
        self.assertEqual(again.reserve("run1/M3/2", spend.MODEL, 800_000), "r21")

    def test_a_process_that_dies_with_the_lock_frees_it(self):
        child = self.child("with spend.locked(spend.LEDGER): os._exit(3)\n")
        child.communicate(timeout=60)
        self.assertEqual(self.ledger.status()["left"], 100)

    def test_a_timed_out_request_stays_reserved(self):
        name = self.ledger.reserve("run1/M6/1", spend.MODEL, 100_000)
        for unknown in (None, {}, usage() | {"output_tokens": None}, usage(new=-1), usage(new=1.5),
                        usage(written=1, cache_creation={"ephemeral_1h_input_tokens": 2})):
            with self.assertRaisesRegex(spend.Refused, "stays reserved"):
                self.ledger.settle(name, unknown)
        self.assertEqual((spend.Ledger().status()["open"], spend.Ledger().status()["reserved"]), ([name], 0.82))

    def test_the_unit_caps(self):
        for n in range(4):
            self.ledger.reserve("run1/M6/1", spend.MODEL, 100_000)
        with self.assertRaisesRegex(spend.Refused, "a unit of M6"):  # 5 x 0.82 is more than 4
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
            self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="0.81")
        self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="0.82")
        with self.assertRaisesRegex(spend.Refused, "credit that is left"):  # the open one counts too
            self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000, credit_left="1.63")
        self.fill(18)
        self.ledger.reserve("run1/M3/2", spend.MODEL, 1_000_000)
        with self.assertRaisesRegex(spend.Refused, "under the cap"):
            self.ledger.reserve("run1/M3/3", spend.MODEL, 1_000_000, credit_left="1000000")

    def test_a_damaged_or_missing_ledger_refuses_everything(self):
        name = self.ledger.reserve("run1/M3/1", spend.MODEL, 100_000)
        good = self.path.read_bytes()
        lines = good.splitlines(keepends=True)
        for what, raw in (("cut off", good[:-20]), ("no line end", good[:-1]), ("empty", b""), ("no first line", lines[1]),
                          ("a changed amount", good.replace(b'"nano":820000000', b'"nano":820000')),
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


class Imports(unittest.TestCase):
    def test_the_code_reads_no_environment_and_opens_no_connection(self):
        allowed = {"__future__", "argparse", "contextlib", "decimal", "fcntl", "hashlib", "json", "msvcrt", "os", "pathlib", "re",
                   "sys", "time"}
        for name in ("check.py", "spend.py"):
            tree = ast.parse(text(name))
            found = {alias.name for node in ast.walk(tree) if isinstance(node, ast.Import) for alias in node.names} \
                | {node.module for node in ast.walk(tree) if isinstance(node, ast.ImportFrom)}
            self.assertLessEqual(found, allowed, name)
            used = {node.attr for node in ast.walk(tree) if isinstance(node, ast.Attribute)}
            self.assertFalse(used & {"environ", "getenv", "putenv", "system", "popen", "home", "expanduser", "expandvars"}, name)


if __name__ == "__main__":
    unittest.main()
