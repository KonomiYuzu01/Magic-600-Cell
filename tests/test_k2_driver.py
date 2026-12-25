"""The driver of K2's solver-agent runs (renderer/shell/k2_reference: driver.py, record.py, window.py, surroundings.py, paid.py, serve.py,
play.py, cards.py, tools.json), played by scripted models on the stand-ins of fakes.py: no window, no input, no network, no model.
The spending ledger is a temporary one. R3-01 to R3-14 are the findings of the driver's third read. Standard library only.
"""
import copy
import itertools
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import zlib
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(FOLDER), str(ROOT / "tests")]

import cards  # noqa: E402
import check  # noqa: E402
import driver  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import play  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import solve_test  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402
from driver import DONE, NOTHING, PART, Exited, Stop  # noqa: E402

TASKS, SCRIPTS = check.load_all()
TASK = {task["id"]: task for task in TASKS["tasks"]}
NAMES = {"M3": {"X": "piece 12", "Z": "piece 40", "the two buffer places": "place 3 and place 9"}, "M5": {"Q": "piece 7"},
         "M9": {"the archive manifest": "small.c600.json", "the claim files": "one.json and two.json and three.json"},
         "M10": {"the two logs": "first.c600log and second.c600log"}, "M11": {"this control": "Rank"}}
# The reasons after which the whole run stops (packet.md, section 6), written out and not taken from the driver.
RUN_STOPS = {"sample data", "wrong identity", "damaged evidence", "private text in reach", "budget refused", "run stopped by the ledger",
             "channel failure", "keys still down", "program still runs", "interrupted"}
SECRET = "Ada Lovelace"  # what the private list of these tests holds


def start(task="M1", **more):
    """The start state of a task, as fixtures.py and the unit's file give it."""
    return {"named": NAMES.get(task, {}), "history": 3, "practice_fixture": "M6/practice" if task == "M6" else None,
            "ready": {"build": fakes.READY["build"], "session": fakes.READY["session"], "services": ["engine"]}} | more


def press(key, *held):
    return {"do": "press", "key": key, "with": list(held)}


def click(x=10, y=20, button="left"):
    return {"do": "click", "x": x, "y": y, "button": button}


def act(*actions):
    return ["act", {"actions": list(actions)}]


def finish(words="I see one turn."):
    return ["finish", {"statement": words}]


CLOSE = press("F4", "Alt")


class Died(BaseException):
    """The driver's process ends here, and nothing of it runs any more."""


class Case(unittest.TestCase):
    """Every test has a folder with one unit's world and evidence."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)  # a client's server may live a moment longer
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name).resolve()
        self.world, self.clock = self.folder / "world", fakes.Clock()
        for patch in (mock.patch.object(spend, "LEDGER", self.folder / "spend" / "ledger.jsonl"), mock.patch.object(record.os, "fsync")):
            patch.start()
            self.addCleanup(patch.stop)

    def unit(self, task="M1", faults=None, limits=None, state=None, ready=None, clock=None, **more):
        """A unit on this test's folder, as a driver begins it that finds there what the ones before left."""
        clock = clock or self.clock
        self.program = fakes.Program(self.world, clock, faults, **(ready or {}))
        view = check.solver_view(TASK[task])
        view["limits"] = view["limits"] | (limits or {})
        return driver.Unit(f"run1/{task}/1", view, "You know the keys", state or start(task), self.program,
                           record.Evidence(self.folder / "evidence", self.world), clock=clock, **more)

    def play(self, unit, *turns):
        """Plays the turns on the port itself; `told` is then every message to the solver, the prompt first."""
        self.told = []

        def talk():
            prompt, first = unit.begin()
            self.told += [prompt, first]
            for turn in turns:
                self.told.append(unit.call(*turn) if turn else unit.silent())
        return unit.played(talk)

    def rows(self, *kinds):
        return [row for row in record.read(self.folder / "evidence")[0] if not kinds or row["kind"] in kinds]

    def ends(self, result, reason, kind=None):
        """The unit has this one end, and its evidence says so and is whole."""
        self.assertEqual(result["reason"], reason, result)
        self.assertEqual(result["stops_run"], reason in RUN_STOPS and result["class"] != "paused", result)
        self.assertEqual(result["class"], kind or driver.REASONS[reason][0])
        if result["head"]:
            rows, _, _ = record.read(self.folder / "evidence", result["head"])
            self.assertEqual((rows[-1]["kind"], rows[-1]["reason"]), ("paused" if result["class"] == "paused" else "end", reason))
        self.assertFalse(self.program.running)
        self.assertEqual(self.program.down, [])


class Tools(Case):
    def test_the_schemas_are_strict_and_closed(self):
        self.assertEqual([(tool["name"], tool["strict"]) for tool in driver.TOOLS.values()], [("act", True), ("finish", True), ("note", True)])

        def look(schema):
            if schema.get("type") == "object":
                self.assertIs(schema["additionalProperties"], False)
                self.assertEqual(schema["required"], list(schema["properties"]))
            # What strict schemas may not hold (bounds are the driver's to check).
            self.assertLessEqual(set(schema), {"type", "properties", "required", "additionalProperties", "description", "enum", "items",
                                               "minItems", "anyOf", "$ref", "$defs"})
            for one in [*schema.get("properties", {}).values(), *schema.get("anyOf", []), *schema.get("$defs", {}).values(),
                        *([schema["items"]] if "items" in schema else [])]:
                look(one)
        for tool in driver.TOOLS.values():
            look(tool["input_schema"])
            self.assertLess(len(tool["description"]), 2_048)  # the subscription's client cuts a longer one

    def test_the_words_say_the_drivers_numbers(self):
        said = json.dumps(list(driver.TOOLS.values()))
        self.assertEqual((driver.ACTIONS, window.SIZE), (8, (1280, 720)))
        for words in ("one to eight", "from 0 to 1279", "from 0 to 719", f"at most {driver.TEXT} characters", f"at most {driver.NOTE} characters"):
            self.assertIn(words, said)

    def test_every_key_can_be_pressed(self):
        keys = set(driver.TOOLS["act"]["input_schema"]["$defs"]["key"]["enum"])
        for binding in solve_test.load_json(check.KEYMAP)["bindings"]:
            self.assertLessEqual(set(binding["key"].split("+")), keys)
        self.assertEqual(set(window.SCAN), keys)


class Packet(unittest.TestCase):
    def test_the_contract_has_every_end_of_a_unit_in_its_place(self):
        section = (FOLDER / "packet.md").read_text(encoding="utf-8").split("## 6. Stop rules", 1)[1].split("## 7.", 1)[0]
        found = {}
        for line in section.splitlines():
            if line.startswith("| ") and '"' in line:
                kinds, unit, run = line.split("|")[1:4]
                for stops_run, reasons in ((False, unit), (True, run)):
                    found |= {reason: (kinds.split(", "), stops_run) for reason in re.findall('"([^"]+)"', reasons)}
        self.assertEqual(set(found), set(driver.REASONS))
        for reason, (kind, stops_run) in driver.REASONS.items():
            self.assertIn(kind, " ".join(found[reason][0]).split(), reason)
            self.assertEqual(found[reason][1], stops_run, reason)

    def test_the_contract_says_the_drivers_numbers(self):
        packet = " ".join((FOLDER / "packet.md").read_text(encoding="utf-8").split())
        for words in (f"{driver.SIZE[0]} x {driver.SIZE[1]} pixels", f"x from 0 to {driver.SIZE[0] - 1} and y from 0 to {driver.SIZE[1] - 1}",
                      f"more than {driver.TEXT:,} characters", f"at most {driver.NOTE:,} characters",
                      "30, 60 and 90 seconds, and the fourth loss in a row"):
            self.assertIn(words, packet)
        self.assertEqual(([paid.PACE * lost for lost in range(1, paid.LOST + 1)], driver.ACTIONS, window.REST, window.CLOSE),
                         ([30, 60, 90], 8, 3, 60))


class Openings(Case):
    def test_every_opening_is_clean_and_comes_from_the_real_cards(self):
        commands = re.compile(r"(?<![\w.])(?:%s)(?!\w|\.\w)" % "|".join(map(re.escape, check.Table().rows)))
        public = check.public_forms(SCRIPTS)
        for name, task in TASK.items():
            text = driver.opening(check.solver_view(task), cards.cards(task["level"]), start(name))
            self.assertNotRegex(text, r"\{(brief|cards of your level|n)\}|[0-9a-f]{64}|\bM\d+\b")
            self.assertIsNone(commands.search(text), name)
            self.assertFalse([other for other, one in TASK.items() if other != name and one["brief"] in text], name)
            for key, value in start(name)["named"].items():
                self.assertIn(f"\n{key}: {value}\n", text)
                text = text.replace(value, "")  # one of M9's files is also an input that its script names
            self.assertFalse([script["id"] for script in SCRIPTS if check.leaks(script, text, public)], name)
            self.assertEqual("What you know: No prior lessons. Use only" in text, name in ("M1", "M11"), name)

    def test_r3_14_the_names_are_bare_and_as_many_as_the_task_says(self):
        def names(task, **more):
            return driver.opening(check.solver_view(TASK[task]), "", start(task, named=NAMES[task] | more))
        for task, field, bad in (
                ("M10", "the two logs", ("one.c600log", "one.c600log and one.c600log", "one and two and three", " and two", "one and  two",
                                         "logs/one and two", "C:one and two", "", None, "one\nand two")),
                ("M9", "the archive manifest", ("a.json and b.json", "folder\\a.json", " a.json", "")),
                ("M9", "the claim files", ("one.json", "one.json and one.json"))):
            names(task)
            for text in bad:
                with self.subTest(field, text=text), self.assertRaisesRegex(Stop, "fixture"):
                    names(task, **{field: text})
        for state in ({"named": {}}, {"named": {"Q": "piece 7", "R": "x"}}, {"history": True}, {"history": None}, {"practice_fixture": "p"}):
            with self.assertRaisesRegex(Stop, "fixture"):
                driver.opening(check.solver_view(TASK["M5"]), "", start("M5", **state))

    def test_each_level_that_has_public_cards_gets_them(self):
        levels, _ = solve_test.ladder()
        for level in set(check.LEVELS) - {"newcomer"}:
            text = cards.cards(level)
            for name in solve_test.PROFILES[level]["passed"]:
                self.assertIn(levels[name]["card"], text)
            self.assertNotRegex(text, r"\[\[|\]\]")
        self.assertIn("\nSticker slot: A fixed place for one sticker;", cards.cards("practitioner"))
        self.assertNotIn("\nFree mode: ", cards.cards("expert"))  # it never reaches the interface

    def test_only_a_newcomer_has_no_card(self):
        self.assertEqual(cards.cards("newcomer"), "")
        for level in ("novice", "master", ""):
            self.assertRaises(LookupError, cards.cards, level)


class Turns(Case):
    def test_a_whole_unit(self):
        result = self.play(self.unit(), act(press("U"), press("R", "Ctrl")), finish())
        self.ends(result, "finish", "finished")
        prompt, first, second = self.told
        self.assertTrue(prompt.startswith("You are using a desktop program for a twisty puzzle. Your goal: I want to see what one turn"))
        self.assertIn("What you know: You know the keys. Use only", prompt)
        self.assertIn("The first 3 move history entries", prompt)
        self.assertEqual((fakes.shown(first[0]), first[1]), ("", "Left: 15 decisions, 80 actions, 15 minutes."))
        self.assertEqual((fakes.shown(second[0]), second[1]), ("U Ctrl+R", "1 done; 2 done.\nLeft: 14 decisions, 78 actions, 14 minutes."))
        self.assertEqual((result["used"], result["refused"], result["note"]), ({"decisions": 2, "actions": 2}, 0, "I see one turn."))
        self.assertEqual([row["kind"] for row in self.rows()], [
            "began", "opened", "seen", "told", "decision", "input", "became", "input", "became", "seen", "told", "decision", "seen",
            "closed", "sealed", "end"])

    def test_a_list_that_is_not_allowed_does_nothing(self):
        many, hold, let = [press("U")] * 9, {"do": "hold", "key": "Shift"}, {"do": "release", "key": "Shift"}
        lists = [
            ([], "one to 8"), (many, "one to 8"), ([press("U")] * 7, "more actions than are left"),
            ([press("Tab", "Alt")], "leaves the program"), ([press("Escape", "Alt")], "leaves the program"),
            ([press("Space", "Alt")], "leaves the program"), ([press("Escape", "Ctrl", "Shift")], "leaves the program"),
            ([{"do": "hold", "key": "Alt"}, press("Tab"), {"do": "release", "key": "Alt"}], "action 2 leaves the program"),
            ([hold, press("U")], "Shift is held and never released"), ([let], "not held"), ([hold, hold, let], "twice"),
            ([hold, press("U", "Shift"), let], "twice"), ([press("U", "Ctrl", "Ctrl")], "twice"),
            ([{"do": "type", "text": ""}], "types no text"), ([{"do": "type", "text": "x" * 1_001}], "more than 1000"),
            ([hold, {"do": "type", "text": "x"}, let], "while a key is held"), ([{"do": "type", "text": "a\nb"}], "control character"),
            ([{"do": "type", "text": "a\u202eb"}], "control character"), ([click(1280, 0)], "outside the picture"),
            ([click(0, 720)], "outside the picture"), ([click(-1, 0)], "outside the picture"),
            ([{"do": "drag", "x": 0, "y": 0, "to_x": 0, "to_y": 720}], "outside the picture"),
            ([{"do": "scroll", "x": 0, "y": 0, "by": 0}], "bounds"), ([{"do": "scroll", "x": 0, "y": 0, "by": -11}], "bounds"),
            ([{"do": "wait", "ms": 0}], "bounds"), ([press("U"), {"do": "wait", "ms": 60_001}], "action 2 has a number")]
        unit = self.unit(limits={"decisions": 50, "actions": 6})
        self.play(unit, *(act(*actions) for actions, _ in lists))
        for (actions, words), told in zip(lists, self.told[2:], strict=True):
            self.assertEqual(len(told), 1)  # no picture: nothing has changed
            self.assertRegex(told[0], f"^Nothing was done: .*{words}.*\\.\nLeft: ", actions)
        self.assertEqual((self.program.done, unit.used, unit.refused), ([], {"decisions": len(lists), "actions": 0}, len(lists)))

    def test_an_input_that_leaves_its_schema_does_nothing(self):
        calls = [["undo", {}], ["note", {"text": "x"}], ["act", {}], ["act", None], ["act", {"actions": press("U")}],
                 ["act", {"actions": [press("U") | {"why": "x"}]}], ["act", {"actions": [{"do": "press", "key": "U"}]}],
                 ["act", {"actions": [{"do": "jump"}]}], ["act", {"actions": ["press"]}], act(press("u")), act(click(True)), act(click(1.0)),
                 act(click(button="middle")), ["finish", {}], ["finish", {"statement": 1}]]
        unit = self.unit(limits={"decisions": 50})
        self.play(unit, *calls)
        self.assertEqual((len(self.told), self.program.done, unit.refused), (2 + len(calls), [], len(calls)))

    def test_an_input_that_is_not_done_for_certain_ends_its_list(self):
        for fault, shown in ((NOTHING, "U"), (PART, "U R"), ("lost", "U")):
            with self.subTest(fault):
                self.setUp()
                self.play(self.unit(faults={"do 2": fault}), act(press("U"), press("R"), press("F")))
                became = NOTHING if fault == NOTHING else PART
                self.assertEqual(self.told[2][1].split("\n")[0], f"1 done; 2 {became}; 3 not done.")
                self.assertEqual(fakes.shown(self.told[2][0]), shown)
                self.assertEqual((self.program.calls.count("do"), len(self.rows("input"))), (2, 2))  # and nothing a second time

    def test_no_key_stays_down(self):
        hold = [{"do": "hold", "key": "Shift"}, press("U"), {"do": "release", "key": "Shift"}]
        self.ends(self.play(self.unit(), act(*hold), finish()), "finish", "finished")
        for fault, reason in (({"do 2": RuntimeError("x")}, "driver error"), ({"do 2": Stop("lost focus")}, "lost focus"),
                              ({"do 2": KeyboardInterrupt()}, "interrupted"), ({"neutral 1": ["Shift"]}, "keys still down"),
                              ({"do 3": Stop("lost focus"), "neutral 1": ["Shift"]}, "keys still down"),
                              ({"neutral 2": OSError("x")}, "keys still down")):
            with self.subTest(reason):
                self.setUp()
                self.ends(self.play(self.unit(faults=fault), act(*hold), finish()), reason)
                self.assertIn("close", self.program.calls)

    def test_each_limit_ends_the_unit_as_soon_as_it_is_used_up(self):
        cases = (("decisions", 2, [act(press("U")), act(press("R")), finish()], "U R"),
                 ("actions", 3, [act(press("U"), press("R")), act(press("F")), finish()], "U R F"),
                 ("minutes", 1, [act(press("U"), {"do": "wait", "ms": 60_000}, press("R")), finish()], "U"))
        for name, limit, turns, history in cases:
            with self.subTest(name):
                self.setUp()
                self.ends(self.play(self.unit(limits={name: limit}), *turns), f"{name} used up")
                self.assertEqual(" ".join(self.program.turns()), history)
        self.assertEqual(self.rows("end")[0]["minutes"], 1)  # a wait ends with the time

    def test_a_reply_after_the_time_does_nothing(self):
        for turn in (act(press("U")), finish(), []):
            self.setUp()
            unit = self.unit()
            result = unit.played(lambda: (unit.begin(), self.clock.sleep(900), unit.call(*turn) if turn else unit.silent()))
            self.ends(result, "minutes used up")
            self.assertEqual((result["used"], self.program.done), ({"decisions": 0, "actions": 0}, []))

    def test_without_a_call_there_is_one_reminder(self):
        result = self.play(self.unit(), [], act(press("U")), [], [], finish())
        self.ends(result, "two replies without a call")
        self.assertEqual(self.told[2], ["Use `act` or `finish`.\nLeft: 14 decisions, 80 actions, 15 minutes."])
        self.assertEqual(result["used"]["decisions"], 4)

    def test_a_cut_off_reply_does_nothing(self):
        unit = self.unit()
        unit.played(lambda: (unit.begin(), self.assertEqual(unit.cut(), [
            "Your reply was cut off; nothing was done.\nLeft: 14 decisions, 80 actions, 14 minutes."])))
        self.assertEqual(self.program.done, [])

    def test_the_program_comes_back_where_the_brief_asks_to_close_it(self):
        for name in TASK:
            with self.subTest(name):
                self.setUp()
                result = self.play(self.unit(name), act(press("U"), CLOSE, press("R")), finish())
                self.ends(result, *(("finish", "finished") if name in ("M2", "M4", "M10") else ("the solver closed the program", None)))
                if result["class"] == "finished":
                    self.assertEqual(fakes.shown(self.told[2][0]), "U")
                    self.assertRegex(self.told[2][1], "^1 done; 2 done; 3 not done. The program closed and is open again.\n")
                    self.assertEqual((self.program.calls.count("open"), len(self.rows("exit"))), (2, 1))

    def test_r3_08_an_exit_that_no_input_brought_is_a_crash(self):
        def gone(code):
            def change():
                self.program.running, self.program.code = False, code
            return change
        for code, turns in ((0, [act(press("U"))]), (0, [finish()]), (3, [act(press("U"), CLOSE)])):
            with self.subTest(code=code, turns=turns):
                self.setUp()
                unit = self.unit("M2")
                result = unit.played(lambda: (unit.begin(), (gone(0)() if not code else None), [unit.call(*turn) for turn in turns]))
                if code:  # the solver closed it, and it ended with an error
                    self.setUp()
                    unit = self.unit("M2", {"see 2": Exited(3)})
                    result = self.play(unit, *turns)
                self.ends(result, "crash")
        self.setUp()  # an exit that an earlier input brought is the solver's, also if nothing of the next one was sent
        unit = self.unit("M1")
        self.ends(unit.played(lambda: (unit.begin(), unit.call(*act(press("U"))), gone(0)(), unit.call(*act(press("R"))))),
                  "the solver closed the program")

    def test_finish_needs_the_window(self):
        for fault, reason in ((Stop("no answer from the program"), "no answer from the program"), (Exited(1), "crash"), (b"x" * 40, "wrong size")):
            self.setUp()
            self.ends(self.play(self.unit(faults={"see 2": fault}), finish()), reason)

    def test_the_program_has_to_be_the_units(self):
        cases = (({"sample": True}, "sample data"), ({"build": "c" * 64}, "wrong identity"), ({"session": "another"}, "wrong identity"),
                 ({"services": ["journal"]}, "missing service"), ({"epoch": None}, "incomplete evidence"), ({"more": 1}, "incomplete evidence"))
        for ready, reason in cases:
            with self.subTest(reason):
                self.setUp()
                self.ends(self.play(self.unit(ready=ready), finish()), reason)
                self.assertEqual((self.told, self.rows("seen", "told")), ([], []))
        self.setUp()  # after a restart too
        self.ends(self.play(self.unit("M2", {"open 2": fakes.READY | {"session": "another"}}), act(CLOSE), finish()), "wrong identity")

    def test_nobody_gets_a_picture_while_a_private_text_is_in_reach(self):
        self.ends(self.play(self.unit(search=lambda: ["a file name holds private text 1"]), finish()), "private text in reach")
        self.assertEqual((self.told, self.rows("seen", "told"), self.program.calls), ([], [], ["open", "neutral", "close"]))
        self.setUp()  # and the program may have written one before it was closed
        found = iter([[], ["events/1 holds private text 2"]])
        self.ends(self.play(self.unit("M2", search=lambda: next(found)), act(CLOSE), finish()), "private text in reach")
        self.assertEqual(len(self.rows("seen")), 1)

    def test_a_unit_has_one_end_the_strongest(self):
        reasons = {"finish": 0, "two replies without a call": 1, "crash": 2, "lost focus": 2, "damaged evidence": 3, "interrupted": 3}
        for first, second in itertools.permutations(reasons, 2):
            self.setUp()
            unit = self.unit()
            unit.ends.append(Stop(first))
            strongest = first if reasons[first] >= reasons[second] else second
            result = unit.end(Stop(second))
            self.assertEqual((result["reason"], len(result["also"])), (strongest, 1), (first, second))
        self.assertEqual({reason for reason, (_, stops) in driver.REASONS.items() if stops}, RUN_STOPS)
        self.setUp()  # what fails after a good finish is not lost
        self.ends(self.play(self.unit(faults={"close 1": {"code": 3, "ended": False}}), finish()), "crash")
        self.setUp()
        self.ends(self.play(self.unit(faults={"close 1": {"code": 1, "ended": True}}), finish()), "crash")
        self.setUp()
        result = self.play(self.unit(faults={"close 1": OSError("denied")}), finish())
        self.assertEqual((result["reason"], result["also"]), ("program still runs", [["finish", "I see one turn."]]))

    def test_r3_12_evidence_that_cannot_be_written_stops_the_run(self):
        self.play(self.unit(), act(press("U")), finish())
        for number in range(1, len(self.rows()) + 1):
            for error in (OSError("disk full"), record.Damaged("somebody else")):
                with self.subTest(number=number):
                    self.setUp()
                    unit = self.unit()
                    real, count = unit.evidence.put, itertools.count(1)

                    def put(*given, **fields):
                        if next(count) == number:
                            raise error
                        return real(*given, **fields)
                    unit.evidence.put = put
                    result = self.play(unit, act(press("U")), finish())
                    self.assertEqual((result["class"], result["reason"], result["stops_run"]), ("infrastructure", "damaged evidence", True))
                    self.assertFalse(self.program.running)


class Records(Case):
    def test_a_row_that_somebody_changes_is_seen(self):
        head = self.play(self.unit(), act(press("U")), finish())["head"]
        folder = self.folder / "evidence"
        log, frame = folder / "log-1.jsonl", next((folder / "frames").iterdir())
        whole, picture = log.read_bytes(), frame.read_bytes()
        lines = whole.splitlines(keepends=True)
        for changed in (whole.replace(b'"U"', b'"R"'), b"".join(lines[:4] + lines[5:]), b"".join([*lines[:4], lines[5], lines[4], *lines[6:]]),
                        b"".join(lines[1:]), whole + lines[-1], whole + b"[]\n", b"".join(lines[:-1])):
            log.write_bytes(changed)
            self.assertRaises(record.Damaged, record.read, folder, head)
        log.write_bytes(whole)
        record.read(folder, head)
        frame.write_bytes(picture + b"x")
        self.assertRaises(record.Damaged, record.read, folder, head)
        frame.unlink()
        self.assertRaises(record.Damaged, record.read, folder, head)

    def test_two_drivers_never_write_one_log(self):
        first, second = (record.Evidence(self.folder / "evidence", self.world) for _ in range(2))
        first.put("began")
        self.assertRaises(record.Damaged, second.put, "began")

    def test_r3_07_a_journal_only_grows(self):
        for change, damaged in ((lambda data: data[:-1], True), (lambda data: b"", True), (lambda data: data.replace(b"U", b"R", 1), True),
                                (lambda data: data + data[:20], False)):
            self.setUp()
            unit = self.unit()

            def talk():
                unit.begin()
                unit.call(*act(press("U"), press("R")))
                self.program.journal.write_bytes(change(self.program.journal.read_bytes()))
                unit.call(*finish())
            self.ends(unit.played(talk), "damaged evidence" if damaged else "finish", None if damaged else "finished")
        size, digest = self.rows("sealed")[0]["journal"]  # a torn record at the end is none, as for the program itself
        data = self.program.journal.read_bytes()
        self.assertEqual((size, digest), (record.whole(data), record.sha(data[:size])))
        self.assertLess(size, len(data))


class Pauses(Case):
    def test_a_long_unit_goes_on_in_a_new_conversation(self):
        rest = iter([False, False, False, True])
        unit = self.unit(long=True, rest=lambda: next(rest))
        result = self.play(unit, act(press("U")), ["note", {"text": "First U, then {n}."}], act(press("R")))
        self.ends(result, "paused")
        self.assertEqual(self.told[3], ["The note is kept.\nLeft: 13 decisions, 79 actions, 14 minutes."])
        self.clock.sleep(10**6)  # the pause costs nothing
        unit = self.unit(long=True)
        self.assertEqual(unit.left(), "Left: 12 decisions, 78 actions, 14 minutes.")
        self.ends(self.play(unit, act(press("F")), finish()), "finish", "finished")
        self.assertIn("Your last note to yourself: First U, then {n}.\nLeft: 12 decisions", self.told[1][1])
        self.assertEqual((fakes.shown(self.told[1][0]), " ".join(self.program.turns())), ("U R", "U R F"))
        self.assertEqual((unit.used, len(self.rows("began"))), ({"decisions": 5, "actions": 3}, 2))
        self.assertRaisesRegex(Stop, "the unit has ended", self.unit, long=True)

    def test_only_a_long_unit_has_notes_and_pauses(self):
        self.assertEqual([tool["name"] for tool in self.unit().tools], ["act", "finish"])
        self.assertEqual([tool["name"] for tool in self.unit(long=True).tools], ["act", "finish", "note"])
        self.ends(self.play(self.unit(rest=lambda: True), finish()), "finish", "finished")
        self.assertRaisesRegex(Stop, "none that may be paused", self.unit)
        self.setUp()
        unit = self.unit(long=True)
        self.play(unit, ["note", {"text": "x" * driver.NOTE}], ["note", {"text": "x" * (driver.NOTE + 1)}])
        self.assertEqual((unit.refused, len(self.rows("note"))), (1, 1))

    def test_what_a_pause_may_follow(self):
        for reason in driver.REASONS:
            self.setUp()
            result = self.play(self.unit(long=True, faults={"do 1": Stop(reason)}), act(press("U")))
            pauses = reason in ("paused", "interrupted", "lost focus", "no reply")
            self.ends(result, reason, "paused" if pauses else None)
            if pauses:
                self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")
                self.setUp()  # not if anything else went wrong with it
                self.ends(self.play(self.unit(long=True, faults={"do 1": Stop(reason), "close 1": {"code": 3, "ended": False}}),
                                    act(press("U"))), "interrupted" if reason == "interrupted" else "crash" if reason == "paused" else reason,
                          None)

    def test_a_unit_goes_on_only_as_it_began(self):
        def paused():
            self.setUp()
            self.ends(self.play(self.unit(long=True, rest=lambda: bool(self.program.done)), act(press("U"))), "paused")
        for change, words in (
                (dict(limits={"decisions": 99}), "not the unit"), (dict(state=start(history=4)), "not the unit"), (dict(task="M7"), "not the unit"),
                (lambda: (self.world / "session" / "layout").write_text("x"), "during the pause"),
                (lambda: self.program.turn("R"), "during the pause"), (lambda: self.program.journal.write_bytes(b""), "does not begin as it did")):
            paused()
            more = change if isinstance(change, dict) else change() and {}
            with self.assertRaisesRegex(Stop, words):
                self.unit(**({"long": True} | (more or {})))

    def test_a_driver_that_dies_at_any_point_changes_no_history(self):
        """K2-P4-11: before and after each call of the window and each write, between an input and its effect, and in the middle of
        the end. The solver looks and does what is missing; the driver repeats nothing."""
        goal = ["U", "R"]

        def solve(unit):
            answer = unit.begin()[1]
            while True:
                turns = fakes.shown(answer[0]).split()
                answer = unit.call(*(finish() if turns == goal else act(press(goal[len(turns)]))))

        def dying(step):
            """Runs the unit with a driver that dies at this step, and answers whether it did."""
            unit, count = self.unit(long=True), itertools.count(1)

            def mortal(owner, name):
                real = getattr(owner, name)

                def call(*given, **fields):
                    if next(count) == step:
                        raise Died
                    answer = real(*given, **fields)
                    if next(count) == step:
                        raise Died
                    return answer
                setattr(owner, name, call)
            for owner, names in ((self.program, ("open", "see", "do", "neutral", "close")), (unit.evidence, ("put", "frame", "files"))):
                for name in names:
                    mortal(owner, name)
            try:
                self.ends(unit.played(lambda: solve(unit)), "finish", "finished")
            except Died:
                return True
            finally:
                self.programs.append(self.program)
            return False
        steps, unknown = 0, 0
        for step in itertools.count(1):
            self.setUp()
            self.programs = []
            if not dying(step):
                break
            steps += 1
            if step % 3 == 0:  # some die twice
                dying(step // 2)
            if not self.rows("end"):
                self.assertFalse(dying(0))
            self.assertEqual(self.program.turns(), goal, step)
            inputs = [row for row in self.rows("input")]
            self.assertLessEqual(sum(program.calls.count("do") for program in self.programs), len(inputs))
            unknown += any(row["unknown"] for row in self.rows("began"))
        self.assertGreater(steps, 60)
        self.assertGreater(unknown, 6)

    def test_what_a_cut_off_write_left_is_named_and_not_read(self):
        with self.assertRaises(Died):
            unit = self.unit(long=True)
            self.program.faults = {"do 1": Died()}
            self.play(unit, act(press("U")))
        log = self.folder / "evidence" / "log-1.jsonl"
        log.write_bytes(log.read_bytes() + b'{"before": "12')
        self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")
        began = self.rows("began")[1]
        self.assertEqual((began["torn"], began["unknown"]), ([[14, record.sha(b'{"before": "12')]], self.rows("input")[0]["n"]))


class Surroundings(Case):
    MACHINE = {"SystemRoot": "C:\\Windows", "USERNAME": "ada", "COMPUTERNAME": "ENGINE-1", "UserProfile": "C:\\Users\\ada", "PATH": "C:\\Tools",
               "ProgramData": "C:\\ProgramData", "GEMINI_API_KEY": "g-1", "ANTHROPIC_API_KEY": "a-1", "TEMP": "C:\\Users\\ada\\Temp"}

    def test_the_environment_is_new_and_names_nobody(self):
        world = Path("W:/unit")
        found = surroundings.environment(world, {"M600_EVENTS_DIR": "e"}, self.MACHINE)
        self.assertEqual({name: found[name] for name in ("SYSTEMROOT", "PATH", "M600_EVENTS_DIR", "PROGRAMDATA")}, {
            "SYSTEMROOT": "C:\\Windows", "PATH": "C:\\Windows\\System32;C:\\Windows", "M600_EVENTS_DIR": "e", "PROGRAMDATA": "C:\\ProgramData"})
        for name in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
            self.assertTrue(Path(found[name]).is_relative_to(world), name)
        self.assertNotRegex(json.dumps(found), "(?i)ada|engine-1|g-1|a-1|tools")

    def made(self):
        """A start state as fixtures.py leaves it."""
        made = self.folder / "made" / "M1"
        (made / "session").mkdir(parents=True)
        (made / "session" / "journal").write_bytes(b"")
        return made, {"files_digest": fixtures.digest(made)}

    def test_a_world_is_new_and_has_the_start_state_of_its_record(self):
        made, state = self.made()
        surroundings.prepare(self.world, made, state)
        self.assertTrue((self.world / "session" / "journal").exists() and (self.world / "home" / "roaming").is_dir())
        with self.assertRaisesRegex(Stop, "not empty"):
            surroundings.prepare(self.world, made, state)
        for bad in ({}, {"files_digest": "0" * 64}):
            with self.assertRaisesRegex(Stop, "not the one of its record"):
                surroundings.prepare(self.folder / "other", made, bad)

    def test_the_search_finds_a_private_text_wherever_it_stands(self):
        listed, program = self.folder / "private.txt", self.folder / "program"
        listed.write_text(f"{SECRET}\nD:\\w\\Secret Project\n", encoding="utf-8")
        texts = surroundings.private(listed, self.MACHINE)
        self.assertLessEqual({"ada", "ENGINE-1", "C:\\Users\\ada", SECRET, "D:\\w\\Secret Project", str(Path.home()), str(ROOT)}, set(texts))
        texts = [SECRET, "D:\\w\\Secret Project"]
        program.mkdir()
        (self.world / "session").mkdir(parents=True)
        (program / "game.exe").write_bytes(b"\0" * 100)

        def search(command=(), **added):
            with mock.patch.object(surroundings.os, "environ", self.MACHINE):
                return surroundings.Search(texts, self.world, program, list(command), added)()
        self.assertEqual(search(["game.exe"], NAME="x"), [])
        for data in (b"by ada lovelace.", SECRET.encode("utf-16-le"), b'"D:\\\\w\\\\Secret Project\\\\x"', b"file:///d:/w/secret project/x"):
            for place in (self.world / "session" / "layout", program / "data.pck"):
                place.write_bytes(b"\1" + data)
                found = search()
                self.assertEqual(len(found), 1, data)
                self.assertRegex(found[0], r"^(session/layout|data\.pck) holds private text [12]$")
                place.unlink()
        (self.world / f"by {SECRET}.txt").write_bytes(SECRET.encode())
        self.assertEqual(search(), ["a file name holds private text 1", "a file with such a name holds private text 1"])
        (self.world / f"by {SECRET}.txt").unlink()
        self.assertEqual(search([f"--user={SECRET}"], WHO=SECRET), ["the command holds private text 1", "the variable WHO holds private text 1"])
        with mock.patch.object(Path, "read_bytes", side_effect=PermissionError), self.assertRaises(PermissionError):
            Path("x").read_bytes()
        (self.world / "session" / "journal").write_bytes(b"x")
        with mock.patch.object(Path, "read_bytes", side_effect=PermissionError):
            self.assertIn("session/journal cannot be read", search())

    def test_a_private_text_too_short_to_look_for_is_refused(self):
        listed = self.folder / "private.txt"
        listed.write_text("\nab\n", encoding="utf-8")
        with self.assertRaisesRegex(Stop, r"private text \d+ is too short"):
            surroundings.private(listed, self.MACHINE)


class Windows(Case):
    """window.py on the calls of a Windows that is not there."""

    def setUp(self):
        super().setUp()
        self.api, self.ready = fakes.Windows(), self.folder / "ready.json"
        self.ready.write_text(json.dumps(fakes.READY), encoding="utf-8")
        plain = bytearray(4 * 1280 * 720)
        plain[0] = 1
        self.api.pixels = [bytes(plain)]
        self.window = window.Window(lambda: (["game.exe"], {"A": "b"}, self.folder, self.ready), self.api, self.clock)

    def opened(self, **faults):
        self.window.open()
        self.api.log.clear()
        self.api.calls, self.api.faults = [], {name.replace("_", " "): fault for name, fault in faults.items()}
        return self.window

    def test_an_action_as_events(self):
        down, up = ("key", "Ctrl", True), ("key", "Ctrl", False)
        cases = ((press("Z", "Ctrl"), [down, ("key", "Z", True), ("key", "Z", False), up]), ({"do": "hold", "key": "Ctrl"}, [down]),
                 ({"do": "release", "key": "Ctrl"}, [up]),
                 ({"do": "type", "text": "a\U0001d11e"}, [("letter", code, state) for code in (0x61, 0xD834, 0xDD1E) for state in (True, False)]),
                 ({"do": "move", "x": 1, "y": 2}, [("move", 1, 2)]),
                 (click(1, 2, "right"), [("move", 1, 2), ("button", "right", True), ("button", "right", False)]),
                 ({"do": "scroll", "x": 1, "y": 2, "by": 2}, [("move", 1, 2), ("wheel", -1), ("wheel", -1)]),
                 ({"do": "scroll", "x": 1, "y": 2, "by": -1}, [("move", 1, 2), ("wheel", 1)]))
        for action, wanted in cases:
            self.assertEqual(window.events(action), wanted)
        drag = window.events({"do": "drag", "x": 0, "y": 100, "to_x": 100, "to_y": 0})
        self.assertEqual((drag[:3], drag[-2:], len(drag)), (
            [("move", 0, 100), ("button", "left", True), ("move", 10, 90)], [("move", 100, 0), ("button", "left", False)], 13))

    def test_an_event_as_windows_takes_it(self):
        desktop = (-1920, 0, 4480, 1440)

        def keyboard(event):
            return struct.unpack("<I4xHHII4xQ8x", window.packed(event, desktop))[:5]

        def mouse(event):
            return struct.unpack("<I4xiiIII4xQ", window.packed(event, desktop))[:6]
        self.assertEqual(keyboard(("key", "A", True)), (1, 0, 0x1E, 0x08, 0))
        self.assertEqual(keyboard(("key", "Delete", False)), (1, 0, 0x53, 0x0B, 0))
        self.assertEqual(keyboard(("letter", 0xE9, False)), (1, 0, 0xE9, 0x06, 0))
        self.assertEqual(mouse(("button", "right", False)), (0, 0, 0, 0, 0x10, 0))
        self.assertEqual(mouse(("wheel", -1)), (0, 0, 0, 2**32 - 120, 0x800, 0))
        for x, y in ((-1920, 0), (0, 0), (2559, 1439), (1033, 517)):  # as Windows turns them back into pixels
            _, dx, dy, _, flags, _ = mouse(("move", x, y))
            self.assertEqual((dx * 4480 // 65536 - 1920, dy * 1440 // 65536, flags), (x, y, 0xC001))
        self.assertEqual({len(window.packed(event, desktop)) for event in (("key", "A", True), ("wheel", 1))}, {40})
        self.assertEqual([window.SCAN[key] for key in ("Escape", "0", "Enter", "Ctrl", "QuoteLeft", "Shift", "Slash", "Alt", "Space", "F10", "F12",
                                                       "Up", "PageDown")],
                         [1, 11, 28, 29, 41, 42, 53, 56, 57, 68, 88, 0xE048, 0xE051])

    def test_a_picture_is_plain_pixels(self):
        made = window.png(bytes(range(4 * 6)), 3, 2)
        self.assertEqual(spend.png_size(paid.blocks([made])[0]["source"]["data"]), (3, 2))
        self.assertEqual(zlib.decompress(made[made.index(b"IDAT") + 4:-16]), bytes([0, 2, 1, 0, 6, 5, 4, 10, 9, 8, 0, 14, 13, 12, 18, 17, 16, 22, 21, 20]))

    def test_the_program_starts_and_comes_to_the_front(self):
        self.assertEqual(self.window.open(), fakes.READY)
        self.assertEqual(self.api.log, [("empty clipboard", None), ("start", ["game.exe"], {"A": "b"}, self.folder)])
        self.assertEqual(self.api.focus, self.api.OURS)

    def test_what_keeps_a_window_from_opening(self):
        cases = ((dict(language=0x0407), {}, "wrong keyboard"), (dict(found=[]), {}, "no answer"), (dict(found=[11, 22]), {}, "no answer"),
                 ({}, {"bring to front 1": True}, "lost focus"), ({}, {f"empty clipboard {n}": True for n in range(1, 99)}, "private text"),
                 (dict(down={"Ctrl"}), {f"send {n}": True for n in range(1, 9)}, "keys still down"))
        for state, faults, reason in cases:
            with self.subTest(reason):
                self.setUp()
                vars(self.api).update(state, faults=faults)
                with self.assertRaisesRegex(Stop, reason):
                    self.window.open()
        self.setUp()
        self.ready.write_text('{"build"', encoding="utf-8")
        with self.assertRaisesRegex(Stop, "no answer"):
            self.window.open()
        self.assertGreaterEqual(self.clock.now, window.OPEN)
        self.setUp()
        self.api.exit = 5
        self.assertRaises(Exited, self.window.open)
        self.setUp()  # what a killed driver held down is let go
        self.api.down = {"Ctrl", "left"}
        self.window.open()
        self.assertEqual(self.api.down, set())

    def test_a_picture_is_the_window_at_rest(self):
        one, two = (bytes([n]) + self.api.pixels[0][1:] for n in (2, 3))
        self.opened()
        self.api.pixels = [one, two, two]
        self.assertEqual(self.window.see(), window.png(two, 1280, 720))
        self.assertEqual(self.api.calls.count("draw"), 3)
        self.api.pixels = [bytes([n]) + one[1:] for n in range(200)]  # it never rests
        before = self.clock.now
        self.window.see()
        self.assertLess(self.clock.now - before, window.REST + 2)

    def test_without_the_windows_own_picture_there_is_none(self):
        for state, faults, error in ((dict(pixels=[None]), {}, "no answer"), (dict(pixels=[bytes(4 * 1280 * 720)]), {}, "empty"),
                                     ({}, {"answers_1": True}, "does not answer"), ({}, {"size_1": (1280, 700)}, "wrong size"),
                                     (dict(found=[]), {}, "still runs")):
            with self.subTest(error):
                self.setUp()
                self.opened(**faults)
                vars(self.api).update(state)
                with self.assertRaisesRegex(Stop, error):
                    self.window.see()
        self.setUp()
        self.opened()
        self.api.exit = 0
        self.assertRaises(Exited, self.window.see)

    def test_an_action_is_sent_to_the_window_alone(self):
        self.opened()
        self.assertEqual(self.window.do(click(3, 4)), DONE)
        self.assertEqual(self.api.log, [("empty clipboard", 77), ("move", 103, 54), ("button", "left", True), ("button", "left", False)])
        other = fakes.Windows.OTHER
        cases = (({"under_1": other}, NOTHING, 0), ({"under_2": other}, PART, 1), ({"send_1": True}, NOTHING, 0), ({"send_2": True}, PART, 1),
                 ({"pointer_1": (900, 900)}, PART, 1), ({"front_1": other}, "lost focus", 0), ({"front_3": other}, "lost focus", 2))
        for faults, outcome, sent in cases:
            with self.subTest(faults):
                self.setUp()
                self.opened(**faults)
                if outcome == "lost focus":
                    self.assertRaisesRegex(Stop, outcome, self.window.do, click(3, 4))
                else:
                    self.assertEqual(self.window.do(click(3, 4)), outcome)
                self.assertEqual(len(self.api.log) - 1, sent)
                self.assertEqual((self.window.neutral(), self.api.down), ([], set()))

    def test_a_program_that_closes_during_an_action(self):
        for change in (dict(exit=0), dict(found=[])):  # it has ended, or it is still about to
            self.setUp()
            self.opened(front_3=fakes.Windows.OTHER)
            real, count = self.api.send, itertools.count(1)

            def send(event):
                if next(count) == 2:
                    vars(self.api).update(change)
                return real(event)
            self.api.send = send
            self.assertEqual(self.window.do(CLOSE), PART)
            self.window.neutral()
            self.assertEqual(self.api.down, set())
        self.setUp()
        self.opened()
        self.api.exit = 0
        self.assertRaises(Exited, self.window.do, press("U"))
        self.assertEqual(self.api.log, [])

    def test_a_key_that_stays_down_is_named(self):
        self.opened(is_down_1=True)
        self.window.do({"do": "hold", "key": "Shift"})
        self.assertEqual(self.window.neutral(), ["Shift"])
        self.assertEqual(self.window.neutral(), [])

    def test_the_clipboard_holds_nothing_of_another_program(self):
        self.opened(**{f"empty clipboard {n}".replace(" ", "_"): True for n in range(1, 99)})
        self.assertRaisesRegex(Stop, "private text in reach", self.window.do, press("V", "Ctrl"))
        self.assertEqual(self.api.down, set())

    def test_the_program_is_closed_or_ended(self):
        self.opened()
        self.assertEqual(self.window.close(), {"code": 0, "ended": False})
        self.assertEqual(self.api.log, ["ask to close", "end job"])
        self.assertEqual(self.window.close(), {"code": None, "ended": False})
        self.setUp()
        self.opened(ask_to_close_1=True)
        self.assertEqual(self.window.close(), {"code": 1, "ended": True})
        self.assertGreaterEqual(self.clock.now, window.CLOSE)
        self.setUp()
        self.opened(ask_to_close_1=True, end_job_1=True)
        self.assertRaisesRegex(Stop, "program still runs", self.window.close)

    @unittest.skipUnless(sys.platform == "win32", "the calls of Windows")
    def test_the_calls_of_windows_exist(self):
        """Only their names and types, and what changes nothing: no window opens and no input is sent."""
        api = window.Api()
        self.assertEqual(api.windows(0), [])
        self.assertFalse(api.exists(0))
        self.assertGreater(api.GetSystemMetrics(78), 0)

    @unittest.skipUnless(sys.platform == "win32", "the calls of Windows")
    def test_a_program_ends_with_its_job_and_all_that_it_started(self):
        """With a Python that has no window and starts another one."""
        quiet, api = Path(sys.base_prefix) / "pythonw.exe", window.Api()
        inner = "import os, time; open('inner', 'w').write(str(os.getpid())); time.sleep(60)"
        for end in (api.end_job, lambda: api.CloseHandle(api.job)):  # the driver ends it, or dies
            process = api.start([str(quiet), "-c", f"import subprocess, sys; subprocess.run([sys.executable, '-c', {inner!r}])"],
                                dict(os.environ), self.folder)
            until = time.monotonic() + 20
            while not (self.folder / "inner").exists() or not (pid := (self.folder / "inner").read_text()):
                self.assertLess(time.monotonic(), until)
                time.sleep(0.05)
            self.assertEqual((process.poll(), api.windows(process.pid)), (None, []))
            end()
            self.assertIsNotNone(process.wait(10))
            while f'"{pid}"' in subprocess.run(["tasklist", "/fi", f"PID eq {pid}", "/fo", "csv", "/nh"], capture_output=True, text=True,
                                               creationflags=0x08000000).stdout:
                self.assertLess(time.monotonic(), until)
                time.sleep(0.05)
            (self.folder / "inner").unlink()
        api.job = None


class Paid(Case):
    """The paid channel up to the bytes of its requests, on a temporary ledger."""

    def setUp(self):
        super().setUp()
        spend.Ledger().create()

    def played(self, unit, turns, faults=None, **more):
        self.line = fakes.Connection(turns, faults, **more)
        return paid.play(unit, paid.channel(unit, "the-key", self.line))

    def test_a_whole_unit(self):
        result = self.played(self.unit("M6"), [[act(press("U"))], [], [act()], "cut", [finish()]])
        self.ends(result, "finish", "finished")
        bodies = self.line.bodies
        self.assertEqual(set(bodies[0]), {"model", "max_tokens", "inference_geo", "service_tier", "metadata", "system", "tools", "tool_choice",
                                          "thinking", "output_config", "cache_control", "messages"})
        self.assertEqual((bodies[0]["metadata"], [tool["name"] for tool in bodies[0]["tools"]]), ({"user_id": "run1/M6/1"}, ["act", "finish"]))
        self.assertEqual(self.line.headers[0], {"x-api-key": "the-key", "anthropic-version": "2026-10-21", "content-type": "application/json"})
        for before, after in itertools.pairwise(bodies):  # the conversation only grows
            self.assertEqual(after["messages"][:len(before["messages"])], before["messages"])
            self.assertEqual({name: after[name] for name in after if name != "messages"}, {name: before[name] for name in before if name != "messages"})
        said = [row["content"] for row in bodies[-1]["messages"] if row["role"] == "user"]
        self.assertEqual([block["type"] for block in said[0]], ["image", "text"])
        self.assertEqual((said[1][0]["type"], said[1][0]["is_error"], [one["type"] for one in said[1][0]["content"]]),
                         ("tool_result", False, ["image", "text"]))
        self.assertTrue(said[2][0]["text"].startswith("Use `act` or `finish`."))
        self.assertTrue(said[3][0]["is_error"])
        self.assertTrue(said[4][0]["text"].startswith("Your reply was cut off; nothing was done."))
        self.assertNotIn("the-key", (self.folder / "evidence" / "log-1.jsonl").read_text())
        booked = sum(row["booked"]["nano"] for row in self.rows("reply"))
        self.assertEqual(spend.Ledger().status()["settled"], booked / spend.USD)
        self.assertEqual([row["digest"] for row in self.rows("sent")],
                         [json.loads(line)["body"] for line in spend.LEDGER.read_text().splitlines() if '"reserve"' in line])

    def test_a_lost_request_is_followed_by_a_new_one(self):
        for fault in (OSError("reset"), TimeoutError(), 500, 529, 429, 408):
            with self.subTest(fault):
                self.setUp()
                unit = self.unit("M6")
                self.ends(self.played(unit, [[act(press("U"))], [finish()]], {"messages 2": fault}), "finish", "finished")
                status = spend.Ledger().status()
                self.assertEqual((status["open"], status["units"]["run1/M6/1"]["requests"]), (["r2"], 3))
                self.assertEqual((unit.used["decisions"], self.clock.now), (2, 33))  # 30 seconds after it, and three pictures
        self.setUp()
        self.ends(self.played(self.unit("M6"), [[finish()]], {f"messages {n}": 529 for n in range(1, 5)}), "no reply")
        self.assertEqual((len(self.line.bodies), self.clock.now), (4, 181))  # after 30, 60 and 90 seconds
        self.setUp()  # a count that is lost has reserved nothing
        self.ends(self.played(self.unit("M6"), [[finish()]], {"count 1": OSError("reset")}), "finish", "finished")
        self.assertEqual((spend.Ledger().status()["open"], [row["open"] for row in self.rows("no reply")]), ([], [None]))

    def test_r3_13_every_request_ends_with_the_limits_of_its_moment(self):
        self.played(self.unit("M6"), [[act(press("U"))], [finish()]], {"messages 1": 529, "messages 2": 529})
        said = [" ".join(block["text"] for block in body["messages"][-1]["content"] if block["type"] == "text") for body in self.line.bodies]
        self.assertEqual([text.rsplit(", ", 1)[1] for text in said[:3]], ["35 minutes.", "34 minutes.", "33 minutes."])

    def test_a_request_that_is_refused_stops_the_run(self):
        for status in (400, 401, 403, 404, 413, 301):
            self.setUp()
            self.ends(self.played(self.unit("M6"), [[finish()]], {"messages 1": status}), "budget refused")
            self.assertEqual((len(self.line.bodies), spend.Ledger().status()["open"]), (1, ["r1"]))

    def test_the_caps(self):
        for error, reason in ((spend.UnitCap("no room"), "unit cap reached"), (spend.Refused("no room"), "budget refused"),
                              (spend.Damaged("no head"), "budget refused")):
            self.setUp()

            def send(asked):
                raise error
            self.ends(paid.play(self.unit("M6"), send), reason)

    def test_r3_12_a_booking_that_says_nothing_stops_the_run(self):
        good = {"id": "r1", "nano": 5, "known": 5, "stop": None, "scope": None}
        reply = {"stop_reason": "tool_use", "content": [{"type": "tool_use", "id": "t", "name": "finish", "input": {"statement": "x"}}]}
        for booked in (None, {}, good | {"nano": -1}, good | {"nano": 5.0}, good | {"nano": True}, good | {"nano": float("nan")},
                       good | {"nano": 4}, good | {"nano": 10**12}, good | {"scope": "unit"}, good | {"stop": "x"}, good | {"scope": "all", "stop": "x"},
                       good | {"more": 1}, {**good, "id": None}):
            self.setUp()
            self.ends(paid.play(self.unit("M6"), lambda asked: (reply, booked)), "channel failure")
        for scope in ("unit", "run"):
            self.setUp()
            result = paid.play(self.unit("M6"), lambda asked: (reply, good | {"stop": "why", "scope": scope}))
            self.ends(result, f"{scope} stopped by the ledger")
            self.setUp()  # and the ledger's stop is not lost with the row that says so
            unit = self.unit("M6")
            put = unit.evidence.put
            unit.evidence.put = lambda kind, **fields: put(kind, **fields) if kind != "reply" else (_ for _ in ()).throw(record.Damaged("full"))
            result = paid.play(unit, lambda asked: (reply, good | {"stop": "why", "scope": scope}))
            self.assertIn(f"{scope} stopped by the ledger", [result["reason"], *(reason for reason, _ in result["also"])])
            self.assertTrue(result["stops_run"])

    def test_r3_11_what_a_reply_may_hold(self):
        text = {"type": "text", "text": "I look."}
        use = {"type": "tool_use", "id": "t", "name": "finish", "input": {"statement": "x"}}
        booked = {"id": "r1", "nano": 5, "known": 5, "stop": None, "scope": None}

        def end(*replies, seconds=0):
            self.setUp()
            left = iter(replies)

            def send(asked):
                self.asked = copy.deepcopy(asked)
                self.clock.sleep(seconds)
                return next(left), booked
            return paid.play(self.unit("M6"), send)
        for why, content in (("tool_use", [text]), ("end_turn", [use]), ("tool_use", None), ("tool_use", "x"), ("tool_use", [None]),
                             ("tool_use", [use | {"input": "x"}]), ("tool_use", [{"type": "tool_use", "name": "finish", "input": {}}]),
                             ("tool_use", [use, {"type": "server_tool_use"}]), ("end_turn", [{"type": "image", "source": {}}]),
                             ("end_turn", [{"text": "x"}]), ("stop_sequence", [text]), ("pause_turn", [text]), ("end_turn", [text | {"text": None}])):
            for seconds in (0, 10**6):  # also if it comes too late
                self.ends(end({"stop_reason": why, "content": content}, seconds=seconds), "unusable reply")
        self.ends(end({"stop_reason": "refusal", "content": None}, seconds=10**6), "refusal by the model")
        self.ends(end({"stop_reason": "tool_use", "content": [use]}, seconds=10**6), "minutes used up")
        broken = {"stop_reason": "schema_enforcement_failed", "content": [use | {"name": "act", "input": {}}]}
        result = end(broken, broken, {"stop_reason": "tool_use", "content": [use]})
        self.ends(result, "finish", "finished")
        self.assertEqual((result["used"]["decisions"], len(self.asked["messages"])), (3, 3))  # thrown away: only the limits are new
        self.assertNotIn("tool_use", json.dumps(self.asked["messages"]))

    def test_only_the_first_call_of_a_reply_is_done(self):
        result = self.played(self.unit("M6"), [[act(press("U")), act(press("R"))], [finish()]])
        self.ends(result, "finish", "finished")
        self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"]), (["U"], 2, 1))
        self.assertEqual([block["is_error"] for block in self.line.bodies[1]["messages"][-1]["content"]], [False, True])

    def simulated(self, task, number=1, faults=None, **more):
        """A unit of all its decisions with the real prompt and the real sizes of what is said."""
        self.world, view = self.folder / f"world-{task}-{number}", check.solver_view(TASK[task])
        self.program = fakes.Program(self.world, self.clock)
        unit = driver.Unit(f"run1/{task}/{number}", view, cards.cards(view["level"]), start(task), self.program,
                           record.Evidence(self.folder / f"evidence-{task}-{number}", self.world), clock=self.clock)
        decisions = view["limits"]["decisions"]
        turns = [[act(click(100, 100), press("U"), {"do": "wait", "ms": 500})] for _ in range(decisions)]
        result = self.played(unit, turns, faults, output=spend.PLAN[task][3], **more)
        return result, spend.Ledger().status()["units"].get(unit.name, {}).get("settled")

    def test_k2_p4_07_all_planned_decisions_fit_under_their_caps(self):
        for task, cap in (("M3", 8), ("M6", 4)):
            with self.subTest(task):
                self.setUp()
                result, cost = self.simulated(task)
                self.assertEqual((result["reason"], len(self.line.bodies)), ("decisions used up", TASK[task]["limits"]["decisions"]))
                self.assertLess(cost, cap)
                self.assertAlmostEqual(cost / spend.planned(task), 1, delta=0.05)  # the plan's numbers are those of the conversation
                # The last reservation still had room, with everything that the unit had paid.
                reserved = max(json.loads(line)["nano"] for line in spend.LEDGER.read_text().splitlines() if '"reserve"' in line)
                self.assertLess(cost + reserved / spend.USD, cap)

    def test_k2_p4_07_a_cache_that_misses_ends_the_unit(self):
        result, cost = self.simulated("M3", misses=(5,))
        self.assertEqual((result["reason"], len(self.line.bodies)), ("unit stopped by the ledger", 5))
        self.assertLess(cost, 1)

    def test_k2_p4_07_requests_without_a_reply_weigh_to_the_end(self):
        """Each request that got lost keeps its worst case. The unit ends before its cap could be passed, and never by a guess."""
        result, cost = self.simulated("M3", faults={f"messages {n}": 529 for n in range(5, 60, 5)})
        status = spend.Ledger().status()
        self.assertEqual((result["reason"], result["stops_run"]), ("unit cap reached", False))
        self.assertGreater(len(self.line.bodies), 20)
        reserved = sum(json.loads(line)["nano"] for line in spend.LEDGER.read_text().splitlines()
                       if '"reserve"' in line and json.loads(line)["id"] in status["open"])
        self.assertLessEqual(cost + reserved / spend.USD, 8)

    def test_k2_p4_07_earlier_runs_and_the_run_cap(self):
        """Units of the runs before weigh too: with less than a reservation left nothing is sent, and the run stops."""
        with mock.patch.object(spend, "CAP", 7 * spend.USD):
            done = 0
            for number in range(1, 9):
                result, _ = self.simulated("M6", number)
                status = spend.Ledger().status()
                self.assertLessEqual(status["settled"] + status["reserved"], 7)
                if result["reason"] == "budget refused":
                    break
                done += 1
        self.assertEqual((result["stops_run"], result["reason"]), (True, "budget refused"))
        self.assertGreater(done, 1)


class Subscription(Case):
    """The MCP server, first message by message and then with processes for client and relay."""

    def fresh(self, **more):
        self.setUp()
        unit = self.unit(**more)
        unit.begin()
        return unit

    def ask(self, method, number=1, modern=True, **params):
        if modern:
            params["_meta"] = {serve.META + "protocolVersion": serve.MODERN}
        return self.made.answer({"jsonrpc": "2.0", "id": number, "method": method, "params": params})

    def test_the_protocol_in_both_eras(self):
        self.made = serve.Server(self.fresh())
        found = self.ask("server/discover")["result"]
        self.assertEqual((found["resultType"], found["supportedVersions"][0], found["capabilities"], found["_meta"][serve.META + "serverInfo"]),
                         ("complete", "2026-07-28", {"tools": {}}, serve.INFO))
        tools = self.ask("tools/list")["result"]
        self.assertEqual(([tool["name"] for tool in tools["tools"]], tools["resultType"], tools["cacheScope"]), (["act", "finish"], "complete", "private"))
        self.assertEqual(tools["tools"][0], {"name": "act", "description": driver.TOOLS["act"]["description"],
                                             "inputSchema": driver.TOOLS["act"]["input_schema"]})
        self.assertEqual(self.ask("initialize", modern=False, protocolVersion="2025-06-18")["result"],
                         {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": serve.INFO})
        self.assertEqual(self.ask("initialize", modern=False, protocolVersion="1999-01-01")["result"]["protocolVersion"], "2025-11-25")
        self.assertEqual(set(self.ask("tools/list", modern=False)["result"]), {"tools"})
        self.assertEqual(self.ask("ping", modern=False)["result"], {})
        self.assertEqual(self.ask("resources/list")["error"]["code"], -32601)
        error = self.made.answer({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {
            "_meta": {serve.META + "protocolVersion": "2027-01-01"}}})["error"]
        self.assertEqual((error["code"], error["data"]["requested"], error["data"]["supported"][0]), (-32022, "2027-01-01", "2026-07-28"))
        self.assertIsNone(self.made.answer({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        for message in ([], "x", {"id": 1, "method": "ping"}, {"jsonrpc": "2.0", "id": 1}):
            self.assertEqual(self.made.answer(message)["error"]["code"], -32600)

    def test_a_call_waits_for_the_reply_that_it_stands_in(self):
        self.made = serve.Server(self.fresh())
        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "act", "arguments": act(press("U"))[1]}}

        def replied(number, name, given):
            self.made.replied({"id": f"msg_{number}", "content": [{"type": "text", "text": "x"}, {
                "type": "tool_use", "id": "t", "name": name, "input": given}]})
        self.assertTrue(self.made.waits(message))
        replied(1, "mcp__k2__act", act(press("R"))[1])
        self.assertTrue(self.made.waits(message))  # another one than the solver's
        replied(1, "mcp__k2__act", act(press("U"))[1])
        self.assertFalse(self.made.waits(message))
        result = self.made.answer(message)["result"]
        self.assertEqual(([one["type"] for one in result["content"]], result["isError"], result["content"][0]["mimeType"]),
                         (["image", "text"], False, "image/png"))
        second = message | {"id": 2, "params": {"name": "act", "arguments": act(press("R"))[1]}}
        result = self.made.answer(second)["result"]  # the same reply's: one after another, as the client sends them
        self.assertTrue(result["isError"])
        self.assertIn("a reply has one call", result["content"][0]["text"])
        self.assertEqual((self.program.turns(), self.made.unit.used["decisions"]), (["U"], 1))
        replied(2, "Bash", {"command": "dir"})  # a decision too, which the client itself answers
        self.assertEqual(self.made.unit.used["decisions"], 2)

    def test_a_cancelled_call_is_not_done_and_not_answered(self):
        self.made = serve.Server(self.fresh())
        given = act(press("U"))[1]
        self.made.replied({"id": "msg_1", "content": [{"type": "tool_use", "name": "mcp__k2__act", "input": given}]})
        self.made.cancelled.add(5)
        self.assertIsNone(self.ask("tools/call", 5, name="act", arguments=given))
        self.assertEqual((self.program.turns(), self.made.unit.used["decisions"]), ([], 1))

    def test_the_client_proves_what_it_is(self):
        good = {"tools": ["mcp__k2__act", "mcp__k2__finish"], "mcp_servers": [{"name": "k2", "status": "connected"}], "model": "claude-opus-5-6",
                "apiKeySource": "none"}
        unit = self.fresh()
        for report in (good, good | {"tools": [*good["tools"], "EndConversation"]}, good | {"apiKeySource": "oauth"}):
            made = serve.Server(unit)
            made.begins(report)
            self.assertTrue(made.proven)
        for change in ({"tools": [*good["tools"], "Bash"]}, {"tools": good["tools"][:1]}, {"tools": [*good["tools"], "mcp__k2__note"]},
                       {"mcp_servers": []}, {"mcp_servers": [*good["mcp_servers"], {"name": "x", "status": "connected"}]},
                       {"mcp_servers": [{"name": "k2", "status": "failed"}]}, {"model": "claude-sonnet-5-6"},
                       {"apiKeySource": "ANTHROPIC_API_KEY"}, {"apiKeySource": None}):
            with self.assertRaisesRegex(Stop, "channel failure"):
                serve.Server(unit).begins(good | change)

    def test_the_client_is_started_with_nothing_else(self):
        flags = serve.flags(self.unit(long=True), Path("c"))
        for name, value in (("--tools", ""), ("--setting-sources", "user"), ("--permission-mode", "dontAsk"), ("--model", spend.MODEL),
                            ("--allowedTools", "mcp__k2__act,mcp__k2__finish,mcp__k2__note")):
            self.assertEqual(flags[flags.index(name) + 1], value)
        self.assertLessEqual({"--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--no-session-persistence"}, set(flags))

    def client(self, turns, era="modern", unit=None, deaf=False, **init):
        """Plays with real processes for the client and its server, and answers the result."""
        folder = self.folder / "client"
        folder.mkdir(exist_ok=True)
        (folder / "turns.json").write_text(json.dumps({"turns": turns, "era": era, "deaf": deaf, "init": init}), encoding="utf-8")
        return serve.play(unit or self.unit(clock=time), [sys.executable, "-B", str(ROOT / "tests" / "fakes.py")],
                          surroundings.environment(folder, {}) if sys.platform == "win32" else dict(os.environ), folder)

    def test_a_whole_unit_with_a_client(self):
        for era in ("modern", "legacy"):
            with self.subTest(era):
                self.setUp()
                result = self.client([[act(press("U"))], [], [act(press("R")), act(press("F"))], "cut", [finish()]], era)
                self.ends(result, "finish", "finished")
                self.assertEqual((self.program.turns(), result["used"], result["refused"]), (["U", "R"], {"decisions": 5, "actions": 2}, 1))
                seen = [row["frame"] for row in self.rows("seen")]
                reported = [block["data"] for row in self.rows("client") if row["report"]["type"] == "user"
                            for block in row["report"]["message"]["content"][0]["content"] if block["type"] == "image"]
                self.assertEqual(reported, seen[1:3])  # the client gave the solver these pictures

    def test_a_large_picture_keeps_nobody_waiting(self):
        """The client asks its server before it reads what the driver says, and it may never read an answer."""
        noise = window.png(os.urandom(4 * driver.SIZE[0] * driver.SIZE[1]), *driver.SIZE)
        self.ends(self.client([[finish()]], unit=self.unit(faults={"see 1": noise}, clock=time)), "finish", "finished")
        self.setUp()
        hurried = mock.Mock(monotonic=lambda: 200 * time.monotonic(), sleep=time.sleep)  # its 15 minutes are 5 seconds
        unit = self.unit(faults={"see 2": noise}, clock=hurried)
        with mock.patch.object(serve, "PATIENCE", 10**6):
            self.ends(self.client([[act(press("U"))]], unit=unit, deaf=True), "minutes used up", "solver")
        self.assertEqual(self.program.turns(), ["U"])

    def test_what_ends_a_unit_with_a_client(self):
        for turns, init, reason in ((["gone"], {}, "no reply"), (["refusal"], {}, "refusal by the model"),
                                    ([[finish()]], {"tools": ["Bash"]}, "channel failure")):
            with self.subTest(reason):
                self.setUp()
                self.ends(self.client(turns, **init), reason)
                self.assertEqual(self.program.done, [])
        self.setUp()  # a used-up quota is a pause of a long unit
        self.ends(self.client(["gone"], unit=self.unit(long=True, clock=time)), "no reply", "paused")
        self.ends(self.client([[finish()]], unit=self.unit(long=True, clock=time)), "finish", "finished")


class Channels(Case):
    def test_both_channels_play_the_same_turns_alike(self):
        """K2-P4-10: the same replies give the same words, pictures, counts and end, whoever carries them."""
        turns = [[act(press("U"), press("R"))], [], [act(press("F")), act(press("D"))], "cut", [act(click(5_000, 0))], [["undo", {}]],
                 [act(CLOSE)], [act(press("L"))], [finish()]]
        found = []
        for name in ("paid", "subscription"):
            self.setUp()
            unit = self.unit("M4")
            if name == "paid":
                bill = iter(range(1, 100))
                line = fakes.Connection(turns)

                def send(asked):
                    line.request("POST", "/v1/messages", json.dumps(asked).encode(), {})
                    return json.loads(line.read()), {"id": f"r{next(bill)}", "nano": 1, "known": 1, "stop": None, "scope": None}
                result = paid.play(unit, send)
            else:
                result = Subscription.client(self, turns, unit=unit)
            self.ends(result, "finish", "finished")
            kinds = ("told", "seen", "decision", "refused", "input", "became", "exit", "opened", "end")
            found.append([{name: value for name, value in row.items() if name not in ("before", "n", "at", "head")} for row in self.rows(*kinds)])
        self.assertEqual(*found)
        self.assertEqual(result["used"], {"decisions": 9, "actions": 5})


class Play(Case):
    def file(self, task="M1", **more):
        """The file of a unit, its start state and its program."""
        made, program = self.folder / "made", self.folder / "program"
        (made / task / "session").mkdir(parents=True, exist_ok=True)
        program.mkdir(exist_ok=True)
        (program / "game.exe").write_bytes(b"x")
        (made / f"{task}.json").write_text(json.dumps(start(task) | {"files_digest": fixtures.digest(made / task), "state_digest": "d"}))
        (self.folder / "private.txt").write_text(SECRET, encoding="utf-8")
        config = {"unit": f"run1/{task}/1", "channel": "subscription", "long": False, "start": str(made), "world": str(self.world),
                  "program": str(program), "command": ["{program}/game.exe", "--session", "{world}/session"], "environment": {"M600_EVENTS_DIR": "{events}"},
                  "ready": start()["ready"], "private": str(self.folder / "private.txt"), "client": ["claude.exe"], "login": "L"} | more
        path = self.folder / "unit.json"
        path.write_text(json.dumps(config), encoding="utf-8")
        return path

    def made(self, path, **more):
        """The unit of a file on the fake Windows; the test's own folder may name a person, so only the listed text is looked for."""
        api = fakes.Windows()
        api.pixels = [b"\1" + bytes(4 * 1280 * 720 - 1)]
        real = api.start

        def start(command, environment, folder):
            (Path(environment["M600_EVENTS_DIR"]) / "ready.json").write_text(json.dumps(fakes.READY), encoding="utf-8")
            return real(command, environment, folder)
        api.start = start
        with mock.patch.object(surroundings, "private", lambda path: path.read_text(encoding="utf-8").splitlines()):
            unit, _ = play.made(path, api=api, **more)
        unit.clock = unit.window.clock = self.clock
        return unit, api

    def test_a_unit_from_its_file(self):
        unit, api = self.made(self.file())
        unit.begin()
        _, command, environment, folder = next(row for row in api.log if row[0] == "start")
        self.assertEqual((command, folder), ([f"{self.folder / 'program'}/game.exe", "--session", f"{self.world}/session"], self.world))
        self.assertEqual(environment["M600_EVENTS_DIR"], str(self.world / "events" / "1"))
        self.assertNotIn("USERNAME", environment)
        self.assertIsInstance(unit.call(*act(press("U")))[0], bytes)
        unit.end(Stop("finish"))
        self.assertIn("events/1/ready.json", self.rows("sealed")[0]["files"])
        with self.assertRaisesRegex(Stop, "none that may be paused"):
            self.made(self.file())

    def test_a_long_unit_starts_again_from_its_file(self):
        path = self.file(long=True)
        unit, _ = self.made(path, rest=lambda: True)
        self.assertEqual(unit.played(unit.begin)["class"], "paused")
        unit, api = self.made(path)
        unit.begin()
        self.assertEqual(next(row for row in api.log if row[0] == "start")[2]["M600_EVENTS_DIR"], str(self.world / "events" / "2"))
        unit.end(Stop("finish"))

    def test_a_private_text_in_a_unit_is_found_before_anything_is_shown(self):
        for more in ({"command": ["{program}/game.exe", SECRET]}, {"environment": {"M600_EVENTS_DIR": "{events}", "WHO": SECRET}}):
            self.setUp()
            unit, _ = self.made(self.file(**more))
            result = unit.played(unit.begin)
            self.assertEqual((result["reason"], self.rows("told", "seen")), ("private text in reach", []))
            self.assertNotIn(SECRET, (self.folder / "evidence" / "log-1.jsonl").read_text())

    def test_a_file_that_does_not_hold_what_it_has_to(self):
        for more in ({"channel": "api"}, {"unit": "M1"}, {"unit": "run1/M99/1"}, {"world": "relative"}, {"long": 1}, {"more": 1}):
            with self.assertRaisesRegex(Stop, "fixture"):
                self.made(self.file(**more))
        with mock.patch.dict(os.environ, clear=False), self.assertRaisesRegex(Stop, "ANTHROPIC_API_KEY is not set"):
            os.environ.pop("ANTHROPIC_API_KEY", None)
            self.made(self.file("M3", channel="paid"))
        self.assertFalse(self.world.exists())  # nothing of the unit has begun

    def test_what_the_command_line_answers(self):
        path = self.file()
        for result, code in (({"class": "finished", "stops_run": False}, 0), ({"class": "paused", "stops_run": False}, 0),
                             ({"class": "solver", "stops_run": False}, 1), ({"class": "infrastructure", "stops_run": True}, 2)):
            with mock.patch.object(play, "play", lambda *_: result), mock.patch("builtins.print"):
                self.assertEqual(play.main([str(path)]), code)
        with mock.patch("builtins.print") as printed:
            self.assertEqual(play.main([str(self.folder / "none.json")]), 2)
        self.assertEqual(json.loads(printed.call_args[0][0])["class"], "not begun")


if __name__ == "__main__":
    unittest.main()
