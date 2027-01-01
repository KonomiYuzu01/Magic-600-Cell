"""The driver of K2's solver-agent runs (renderer/shell/k2_reference: driver.py, record.py, window.py, surroundings.py, paid.py, serve.py,
play.py, private_record.py, cards.py, feel.py, tools.json), played by scripted models on the stand-ins of fakes.py: no window, no input, no
network, no model. The spending ledger is a temporary one, and time passes only where a test lets it, except with the processes of the
subscription's channel and with the pipe of the private record. R3-01 to R3-14 are the findings of the driver's third read, R4-01 to R4-19 those of the fourth, R5-1 to R5-5 those of the
fifth, and K2-R1-03 to K2-R1-08 those of the read before run 1. Standard library only.
"""
import ast
import base64
import contextlib
import copy
import http.client
import io
import itertools
import json
import os
import queue
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import zlib
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(FOLDER), str(ROOT / "tests")]

import calls  # noqa: E402
import cards  # noqa: E402
import check  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fakes  # noqa: E402
import feel  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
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
             "channel failure", "keys still down", "program still runs", "interrupted", "driver died"}
NUMBERS = itertools.count(1)  # no two replies have the same id
SECRET = "Ada Lovelace"  # what the private list of these tests holds
FAKE = "sk-fake-5e1f0d"  # stands for an API key


def start(task="M1", **more):
    """The start state of a task, as fixtures.py and the unit's file give it."""
    return {"named": NAMES.get(task, {}), "history": 3, "practice_fixture": "M6/practice/fixture.json" if task == "M6" else None,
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
HOLD = {"do": "hold", "key": "Shift"}, press("U"), {"do": "release", "key": "Shift"}
PREVIEW, COMMIT = press("P"), press("Enter")  # what the fake program does with these
UNSEEN = "What is not done was left out, because the program has put something up that you have not seen yet."


def used(number, name="act", given=None):
    """A call with an id of its own, as a block of a reply."""
    return {"type": "tool_use", "id": f"toolu_{number}", "name": name, "input": act(press("U"))[1] if given is None else given}


class Died(BaseException):
    """The driver's process ends here, and nothing of it runs any more."""


class Case(unittest.TestCase):
    """Every test has a folder with one unit's world and evidence."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)  # a client's server may live a moment longer
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name).resolve()
        self.world, self.clock = self.folder / "world", fakes.Clock()
        for patch in (mock.patch.object(spend, "LEDGER", self.folder / "spend" / "ledger.jsonl"), mock.patch.object(record.os, "fsync"),
                      mock.patch.object(time, "time", self.clock.time)):
            patch.start()
            self.addCleanup(patch.stop)

    def deep(self, world: Path) -> str:
        """The name of a file that the program could write in this world, and that Windows' own limit of 260 characters just allows. In the world
        of an entry, whose name is longer, it does not. The program itself knows no such limit."""
        self.addCleanup(shutil.rmtree, surroundings.far(self.folder), True)
        folder = "home/roaming/" + "d" * (236 - len(str(world)) - 14)
        return f"{folder}/{'f' * (255 - len(str(world)) - len(folder) - 2)}"

    def unit(self, task="M1", faults=None, limits=None, state=None, ready=None, clock=None, **more):
        """A unit on this test's folder, as a driver begins it that finds there what the ones before left."""
        clock = clock or self.clock
        self.program = fakes.Program(self.world, clock, faults, **(ready or {}))
        view = check.solver_view(TASK[task])
        view["limits"] = view["limits"] | (limits or {})
        evidence, self.gone = record.Evidence(self.folder / "evidence", self.world, self.folder / "units" / "unit.json"), False
        real = evidence.put

        def put(kind, **fields):
            if self.gone:
                raise Died
            return real(kind, **fields)
        evidence.put = put
        return driver.Unit(f"run1/{task}/1", view, "You know the keys", state or start(task), self.program, evidence, clock=clock, **more)

    def die(self):
        """The driver's process ends here, and writes nothing any more."""
        self.gone = True
        raise Died

    def answer(self, unit, turn):
        """What the unit says to a reply: the next message, or the answer to its first call."""
        whole = fakes.reply([turn] if isinstance(turn, list) and turn and isinstance(turn[0], str) else turn, next(NUMBERS))
        said = unit.decide(whole)
        if said is not None:
            return unit.tell(said)
        return [unit.serve(block["id"])[0] for block in whole["content"] if block["type"] == "tool_use"][0]

    def play(self, unit, *turns, ask=None):
        """Plays the turns on the port itself; one may be a function that is called when its time comes. `told` is then every message to
        the solver, the prompt first."""
        self.told = [unit.prompt]

        def talk():
            self.told.append(unit.begin())
            for turn in turns:
                self.told.append(self.answer(unit, turn() if callable(turn) else turn))
        return unit.played(talk, ask)

    def hidden(self, *said):
        """The fake key stands in no file of this test and in nothing of what was said."""
        for path in self.folder.rglob("*"):
            if path.is_file() and path.name != "lock":
                self.assertNotIn(FAKE.encode(), path.read_bytes(), path.name)
        for text in said:
            self.assertNotIn(FAKE, text)

    def rows(self, *kinds):
        return [row for row in record.read(self.folder / "evidence")[0] if not kinds or row["kind"] in kinds]

    def ends(self, result, reason, kind=None):
        """The unit has this one end, and its evidence says so and is whole."""
        self.assertEqual(result["reason"], reason, result)
        self.assertEqual(result["stops_run"], reason == "crash" or reason in RUN_STOPS - {"interrupted"} if result["class"] == "paused" else reason in RUN_STOPS, result)
        self.assertEqual(result["class"], kind or driver.REASONS[reason][0])
        if result["head"]:
            rows, _, _ = record.read(self.folder / "evidence", result["head"])
            self.assertEqual((rows[-1]["kind"], rows[-1]["reason"], rows[-1]["class"]), ("result", reason, result["class"]))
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

    def test_r5_4_the_contract_wants_a_look_at_what_the_client_says_itself(self):
        section = (FOLDER / "packet.md").read_text(encoding="utf-8").split("No unit of a formal run starts before", 1)[1].split("## 3.", 1)[0]
        self.assertTrue(any(line.startswith("| ") and "adds to a conversation" in line and "address of its account" in line
                            for line in section.splitlines()))

    def test_the_contract_says_the_drivers_numbers(self):
        packet = " ".join((FOLDER / "packet.md").read_text(encoding="utf-8").split())
        for words in (f"{driver.SIZE[0]} x {driver.SIZE[1]} pixels", f"x from 0 to {driver.SIZE[0] - 1} and y from 0 to {driver.SIZE[1] - 1}",
                      f"more than {driver.TEXT:,} characters", f"at most {driver.NOTE:,} characters",
                      "30, 60 and 90 seconds, and the fourth loss in a row"):
            self.assertIn(words, packet)
        self.assertEqual(([paid.PACE * lost for lost in range(1, paid.LOST + 1)], driver.ACTIONS, window.REST, window.CLOSE),
                         ([30, 60, 90], 8, 3, 60))

    def test_the_contract_says_how_a_list_ends_at_a_preview(self):
        packet = " ".join((FOLDER / "packet.md").read_text(encoding="utf-8").split())
        for words in (f'it adds: "{driver.UNSEEN}"', "the driver waits a quarter of a second", "makes an empty file `previews`, and adds one line for every preview",
                      "| `left out` |", "a preview and its commit are always two decisions", "The result says in `report` whether the report is there",
                      f"USD {spend.planned('M3'):.2f} for a unit of M3"):
            self.assertIn(words, packet)
        self.assertEqual((driver.SETTLE, window.Window.previews.__name__), (0.25, "previews"))
        self.assertNotIn("judge ", packet.lower())  # how a unit is judged stands in checking.md
        self.assertNotIn("preview", driver.UNSEEN)  # a newcomer's cards do not know the word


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

    def test_r3_14_the_names_stay_in_the_folder_and_are_as_many_as_the_task_says(self):
        def names(task, **more):
            return driver.opening(check.solver_view(TASK[task]), "", start(task, named=NAMES[task] | more))
        for task, field, bad in (
                ("M10", "the two logs", ("one.c600log", "one.c600log and one.c600log", "one and two and three", " and two", "one and  two",
                                         "../one and two", "logs//one and two", "/one and two", "logs/./one and two",
                                         "C:one and two", "", None, "one\nand two")),
                ("M9", "the archive manifest", ("a.json and b.json", "folder\\a.json", " a.json", "")),
                ("M9", "the claim files", ("one.json", "one.json and one.json"))):
            names(task)
            for text in (["files/one.c600log and files/two.c600log"] if task == "M10" else []):  # as the start state names them
                self.assertIn(text, names(task, **{field: text}))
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
        for word in ("Straddler", "Height counts", "Alignment domain", "Domain ID"):  # the jumbling puzzle's words, of the first and the last level
            self.assertIn(f"\n{word}: ", cards.cards("researcher"))

    def test_a_long_unit_is_handed_the_method_and_the_tools_and_a_short_one_is_not(self):
        texts = {task["id"]: cards.known(task) for task in check.load_long()["tasks"]}
        for name, text in texts.items():
            for part in check.handover(name):
                self.assertIn(part, text)
            self.assertTrue(text.startswith(cards.cards({"ES": "expert", "EJ": "researcher"}[name])))
            self.assertNotRegex(text, r"[0-9a-f]{64}|\bword\[\d|\bO\d\d\b|<!--")  # no word, no orbit and no digest is given away
        self.assertNotIn(check.handover("ES")[0], texts["EJ"])
        self.assertNotIn(check.handover("EJ")[0], texts["ES"])
        for task in TASK.values():
            self.assertEqual(cards.known(task), cards.cards(task["level"]))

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
        self.assertEqual((fakes.shown(first[0]), first[1]), ("", "Left: 15 decisions, 80 actions, 14 minutes."))
        self.assertEqual((fakes.shown(second[0]), second[1]), ("U Ctrl+R", "1 done; 2 done.\nLeft: 14 decisions, 78 actions, 14 minutes."))
        self.assertEqual((result["used"], result["refused"], result["note"]), ({"decisions": 2, "actions": 2}, 0, "I see one turn."))
        self.assertEqual([row["kind"] for row in self.rows()], [
            "began", "opening", "opened", "seen", "told", "decision", "input", "became", "input", "became", "seen", "moment", "told", "decision", "seen",
            "end", "closed", "sealed", "result"])

    def test_what_the_solver_reads_about_typing_is_what_the_driver_does(self):
        said = (ROOT / "renderer/shell/k2_reference/tools.json").read_text(encoding="utf-8")
        self.assertIn("without a line break: press Enter as an action of its own", said)
        self.assertIn("control character", driver.refusal([{"do": "type", "text": "a\n"}], 10))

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
        calls = [["undo", {}], ["note", {"text": "x"}], ["act", {}], ["act", {"actions": press("U")}],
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
        self.ends(self.play(self.unit(), act(*HOLD), finish()), "finish", "finished")
        for fault, reason in (({"do 2": RuntimeError("x")}, "driver error"), ({"do 2": Stop("lost focus")}, "lost focus"),
                              ({"do 2": KeyboardInterrupt()}, "interrupted"), ({"neutral 2": ["Shift"]}, "keys still down"),
                              ({"do 3": Stop("lost focus"), "neutral 2": ["Shift"]}, "keys still down"),
                              ({"neutral 3": OSError("x")}, "keys still down")):
            with self.subTest(reason):
                self.setUp()
                self.ends(self.play(self.unit(faults=fault), act(*HOLD), finish()), reason)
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
            result = unit.played(lambda: (unit.begin(), self.clock.sleep(900), self.answer(unit, turn)))
            self.ends(result, "minutes used up")
            self.assertEqual((result["used"], self.program.done), ({"decisions": 0, "actions": 0}, []))

    def test_without_a_call_there_is_one_reminder(self):
        result = self.play(self.unit(), [], act(press("U")), [], [], finish())
        self.ends(result, "two replies without a call")
        self.assertEqual(self.told[2], ["Use `act` or `finish`.\nLeft: 14 decisions, 80 actions, 14 minutes."])
        self.assertEqual(result["used"]["decisions"], 4)

    def test_a_cut_off_reply_does_nothing(self):
        unit = self.unit()
        unit.played(lambda: (unit.begin(), self.assertEqual(self.answer(unit, "cut"), [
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

    def test_r4_15_an_exit_is_the_solvers_only_right_after_its_input(self):
        """Crosses who closed the program with what of the input went in, where the brief asks for it (M2) and where not (M1)."""
        def gone(code):
            self.program.running, self.program.code = False, code
        for task, reopened in (("M2", True), ("M1", False)):
            for before, action, fault, code, solver in (
                    (False, press("U"), None, 0, True),  # its own input went in, and the program was gone in the next picture
                    (False, press("U"), PART, 0, True), (False, press("U"), "lost", 0, True),  # perhaps in part
                    (False, press("U"), NOTHING, 0, False),  # nothing went in
                    (True, press("U"), None, 0, False),  # it was gone before, and an earlier input had its picture
                    (False, press("U"), None, 3, False)):
                with self.subTest(task=task, before=before, fault=fault, code=code):
                    self.setUp()
                    unit = self.unit(task, {"do 2": fault, "see 3": lambda: gone(code)})

                    def talk():
                        unit.begin()
                        self.answer(unit, act(press("R")))
                        if before:
                            gone(code)
                        self.answer(unit, act(action))
                        self.answer(unit, finish())
                    result = unit.played(talk)
                    if solver:
                        self.ends(result, *(("finish", "finished") if reopened else ("the solver closed the program", None)))
                    else:
                        self.ends(result, "crash")
        for turn in (finish(), act({"do": "wait", "ms": 5})):  # without any input
            self.setUp()
            unit = self.unit("M2")
            self.ends(unit.played(lambda: (unit.begin(), gone(0), self.answer(unit, turn))), "crash")

    def test_a_window_that_closes_over_unsaved_text_is_no_crash(self):
        """Exit code 4: a draft word, a record's words or a recording was open. It ends the unit and never the run, and only as the solver's
        own act; where the driver closes the window, a finished unit stays finished and one that rests goes on."""
        over = "closed over unsaved text"

        def gone(code):
            self.program.running, self.program.code = False, code
        for task in ("M1", "M2"):  # also where the brief asks to close it
            self.setUp()
            unit = self.unit(task, {"see 2": lambda: gone(4)})
            result = self.play(unit, act(press("U")), finish())
            self.ends(result, over, "solver")
            self.assertEqual((self.program.calls.count("open"), result["stops_run"], self.rows("exit")[0]["code"]), (1, False, 4))
        self.setUp()  # without an input it is the program's own end
        unit = self.unit()
        self.ends(unit.played(lambda: (unit.begin(), gone(4), self.answer(unit, finish()))), "crash")
        for ended, reason in ((False, "finish"), (True, "crash")):  # one that had to be ended has crashed all the same
            self.setUp()
            result = self.play(self.unit(faults={"close 1": {"code": 4, "ended": ended}}), finish())
            self.ends(result, reason)
            self.assertEqual([one for one, _ in result["also"]], ["finish"] if ended else [over])
        self.setUp()
        result = self.play(self.unit(long=True, faults={"do 1": Stop("lost focus"), "close 1": {"code": 4, "ended": False}}), act(press("U")))
        self.ends(result, "lost focus", "paused")
        self.assertEqual([one for one, _ in result["also"]], [over])
        self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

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
                self.assertEqual((self.told[1:], self.rows("seen", "told")), ([], []))
        self.setUp()  # after a restart too
        self.ends(self.play(self.unit("M2", {"open 2": fakes.READY | {"session": "another"}}), act(CLOSE), finish()), "wrong identity")

    def test_nobody_gets_a_picture_while_a_private_text_is_in_reach(self):
        self.ends(self.play(self.unit(search=lambda: ["a file name holds private text 1"]), finish()), "private text in reach")
        self.assertEqual((self.told[1:], self.rows("seen", "told"), self.program.calls), ([], [], ["neutral", "close"]))

    def test_r4_06_a_private_text_that_comes_during_an_action_is_in_no_picture(self):
        for task, action, before in (("M1", press("U"), 1), ("M2", CLOSE, 1)):
            with self.subTest(task):
                self.setUp()
                unit = self.unit(task, search=lambda: ["layout holds private text 2"] if self.program.done else [])
                self.ends(self.play(unit, act(action), finish()), "private text in reach")
                self.assertEqual((len(self.rows("seen")), len(self.rows("told")), len(self.told)), (before, before, before + 1))

    def test_what_stands_in_the_files_that_were_held_is_said_at_the_end(self):
        """The graphics driver keeps its caches to itself while the program runs, and the program writes files as it closes. No picture comes
        after that, so what is found there takes no unit's end from it, and the row and the result name the places."""
        for left in ([], ["home/local/DXCache/a holds private text 2"]):
            with self.subTest(left):
                self.setUp()
                result = self.play(self.unit(search=lambda: left if "close" in self.program.calls else []), finish())
                self.ends(result, "finish", "finished")
                self.assertEqual((self.rows("sealed")[0]["private"], result.get("private")), (left, left or None))
        self.setUp()

        def broken() -> list:
            if "close" in self.program.calls:
                raise OSError(5, "somewhere private")
            return []
        self.ends(self.play(self.unit(search=broken), finish()), "finish", "finished")  # and all is sealed that would have been
        row = self.rows("sealed")[0]
        self.assertEqual((len(row["private"]), bool(row["files"]), "somewhere" in json.dumps(row)), (1, True, False))
        self.assertIn("nobody could look", row["private"][0])

    def test_r4_11_a_stop_of_the_run_is_never_hidden_behind_another_fault(self):
        for strong, ready, search in (("sample data", {"sample": True}, list), ("wrong identity", {"build": "c" * 64}, list),
                                      ("wrong identity", {"session": "another"}, list), ("private text in reach", {}, lambda: ["x"])):
            for weak, more in (("incomplete evidence", {"epoch": None}), ("incomplete evidence", {"more": 1}), ("missing service", {"services": []}),
                               ("incomplete evidence", {"services": None})):
                with self.subTest(strong, more=more):
                    self.setUp()
                    result = self.play(self.unit(ready=ready | more, search=lambda: search() if self.program.running else []), finish())
                    self.ends(result, strong)
                    self.assertIn(weak, [reason for reason, _ in result["also"]])
                    self.assertEqual(self.told[1:], [])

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

    def test_r4_17_evidence_that_cannot_be_written_stops_the_run(self):
        self.play(self.unit(), act(press("U")), finish())
        for number in range(1, len(self.rows()) + 1):
            for error in (OSError("disk full"), record.Damaged("somebody else"), Stop("no reply"), TypeError("no JSON")):
                with self.subTest(number=number, error=error):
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

    def test_r4_09_a_reply_with_anything_malformed_serves_nothing(self):
        good, text = used(1), {"type": "text", "text": "x"}
        thought, hidden = {"type": "thinking", "thinking": "", "signature": "s"}, {"type": "redacted_thinking", "data": "d"}
        for content in ([{"type": "text"}, good], [text | {"text": None}, good], [good, {"type": "thinking", "thinking": "x"}],
                        [{"type": "thinking", "signature": "s"}, good], [thought | {"signature": ""}, good], [{"type": "redacted_thinking"}, good],
                        [hidden | {"data": 5}, good], [good | {"id": ""}], [good | {"id": None}], [good, good], [good, used(2) | {"id": good["id"]}],
                        [good, {"type": "tool_use", "id": "toolu_3", "name": "act"}], [good | {"name": ""}], [good, {"type": "image"}],
                        [good, None], [good, "x"], None, "x", [{"text": "x"}, good], [{}]):
            for whole in ({"stop_reason": "tool_use", "content": content}, {"stop_reason": "end_turn", "content": content}):
                with self.subTest(whole):
                    self.setUp()
                    self.ends(self.play(self.unit(), whole, finish()), "unusable reply")
                    self.assertEqual((self.program.done, self.rows("decision")), ([], []))
        for why, content in (("tool_use", [text]), ("end_turn", [text, good]), ("pause_turn", [text]), (None, [text]), ("stop_sequence", [good])):
            self.setUp()
            self.ends(self.play(self.unit(), {"stop_reason": why, "content": content}, finish()), "unusable reply")
        self.setUp()
        self.ends(self.play(self.unit(), {"stop_reason": "tool_use", "content": [thought, hidden, text, good]}, finish()), "finish", "finished")
        self.assertEqual(self.program.turns(), ["U"])

    def test_r4_03_a_reply_that_did_not_end_well_serves_nothing(self):
        for why, reason in (("max_tokens", "finish"), ("model_context_window_exceeded", "finish"), ("schema_enforcement_failed", "finish"),
                            ("refusal", "refusal by the model")):
            self.setUp()
            result = self.play(self.unit(), {"stop_reason": why, "content": [used(1), used(1)]}, finish())
            self.ends(result, reason)
            self.assertEqual((self.program.done, result["used"]["decisions"]), ([], 2 if reason == "finish" else 0))

    def test_r4_02_a_call_is_known_by_its_id_and_served_once_and_in_order(self):
        def replies(*order):
            """Two calls in one reply and one in the next, and the ids in which they are asked for."""
            self.setUp()
            unit = self.unit()

            def talk():
                unit.begin()
                self.assertIsNone(unit.decide({"stop_reason": "tool_use", "content": [used(1), used(2, given=act(press("R"))[1])]}))
                for number in order:
                    if number == "next":
                        unit.decide({"stop_reason": "tool_use", "content": [used(3, given=act(press("F"))[1])]})
                    else:
                        unit.serve(f"toolu_{number}")
                raise Stop("finish")
            return unit.played(talk)
        self.ends(replies(1, 2, "next", 3), "finish")
        self.assertEqual((self.program.turns(), len(self.rows("decision")), len(self.rows("refused"))), (["U", "F"], 2, 1))
        for order, turns in (((2,), []), ((1, 1), ["U"]), ((1, "next"), ["U"]), ((1, 2, 1), ["U"]), ((1, 2, "next", 1), ["U"]), ((1, 2, 3), ["U"]),
                             ((1, 2, "next", 3, 3), ["U", "F"]), ((1, 2, "next", 3, "next"), ["U", "F"]), ((9,), [])):
            with self.subTest(order):
                self.assertIn(replies(*order)["reason"], ("channel failure", "unusable reply"))
                self.assertEqual(self.program.turns(), turns)
        self.setUp()  # an id of the conversation before the pause is known too
        self.play(self.unit(long=True, rest=lambda: bool(self.program.done)), {"stop_reason": "tool_use", "content": [used(1)]})
        self.ends(self.play(self.unit(long=True), {"stop_reason": "tool_use", "content": [used(1)]}), "unusable reply", "paused")
        self.assertEqual(self.program.turns(), ["U"])

    def test_r4_10_every_reply_is_a_decision_whoever_answers_its_calls(self):
        for last in (act(press("R")), finish()):
            self.setUp()
            unit = self.unit(limits={"decisions": 2})

            def talk():
                unit.begin()
                self.answer(unit, act(press("U")))
                unit.decide({"stop_reason": "tool_use", "content": [used(8), used(9)]})
                unit.drop("toolu_8", "the client took the call back")
                self.answer(unit, last)
            result = unit.played(talk)
            self.ends(result, "decisions used up")
            self.assertEqual((result["used"]["decisions"], self.program.turns()), (2, ["U"]))
        self.setUp()  # and silence after such a reply begins again
        unit = self.unit()

        def silent():
            unit.begin()
            self.answer(unit, [])
            unit.decide({"stop_reason": "tool_use", "content": [used(8)]})
            unit.drop("toolu_8", "there is no such tool")
            self.answer(unit, [])
            self.answer(unit, finish())
        self.ends(unit.played(silent), "finish")


class Previews(Case):
    """The actions of a reply end at a preview. What must never happen: an action after a preview that the solver has not seen, an action
    that is lost without a word, one rule in the paid channel and another in the subscription's, a stop that leaves a key or a button
    down or cuts an action in two. P asks the fake program for a preview, and Enter commits whichever stands."""

    def told_of(self, *turns, slow=0.05, **more):
        """The words of each answer without the limits, and the turns that the program made."""
        unit = self.unit(**more)
        self.program.slow = slow
        self.play(unit, *turns)
        return [said[-1].split("\n")[0] for said in self.told[2:]], self.program.turns()

    def later(self, seconds, turn):
        """A solver that thinks for a while before this reply."""
        self.clock.sleep(seconds)
        return turn

    def test_a_preview_and_its_commit_are_two_decisions(self):
        for slow in (0, 0.05, 0.2):
            with self.subTest(slow):
                self.setUp()
                said, turns = self.told_of(act(PREVIEW, COMMIT, press("U")), act(COMMIT, press("R")), slow=slow)
                self.assertEqual(said, [f"1 done; 2 not done; 3 not done. {UNSEEN}", "1 done; 2 done."])
                self.assertEqual((fakes.shown(self.told[2][0]), turns), ("?1", ["P1", "R"]))
                self.assertEqual([row["used"] for row in self.rows("result")], [{"decisions": 2, "actions": 3}])  # only what was begun

    def test_a_preview_that_takes_its_time_ends_the_list_whenever_it_comes(self):
        said, turns = self.told_of(act(PREVIEW, {"do": "wait", "ms": 5_000}, COMMIT), slow=3)
        self.assertEqual((said, turns), ([f"1 done; 2 done; 3 not done. {UNSEEN}"], []))

    def test_nothing_is_done_on_a_preview_that_came_after_the_picture(self):
        """J4_old_picture: one reply starts a long computation, the solver gets the old picture, and the preview comes while it thinks."""
        unit = self.unit()
        self.program.slow = 20

        def talk():
            self.told = [unit.begin(), self.answer(unit, act(press("U"), PREVIEW))]
            self.clock.sleep(30)
            self.told += [self.answer(unit, act(COMMIT, press("U"))), self.answer(unit, act(COMMIT))]
        unit.played(talk)
        self.assertEqual([fakes.shown(said[0]) for said in self.told], ["", "U", "U ?1", "U P1"])
        self.assertEqual([said[1].split("\n")[0] for said in self.told[1:]], ["1 done; 2 done.", f"1 not done; 2 not done. {UNSEEN}", "1 done."])
        self.assertEqual((unit.used, unit.refused), ({"decisions": 3, "actions": 3}, 0))
        self.assertNotIn("the first surprise", unit.moments)  # the driver stopped here, and nothing surprised anybody

    def test_another_preview_in_the_place_of_the_seen_one_is_a_new_one(self):
        """J4_equal_word_replacement: both look alike, and only the count tells them apart."""
        unit = self.unit()

        def talk():
            unit.begin()
            self.answer(unit, act(PREVIEW))
            self.program.coming.append(self.clock.monotonic() + 1)
            self.clock.sleep(5)
            self.said = self.answer(unit, act(COMMIT))[1]
        unit.played(talk)
        self.assertIn(UNSEEN, self.said)
        self.assertEqual(self.program.turns(), [])

    def test_no_action_is_lost_without_a_word(self):
        unit = self.unit()
        self.play(unit, act(press("U"), PREVIEW, COMMIT, press("R")), act(PREVIEW), act(press("F"), press("D")))
        words = [said[1].split("\n")[0] for said in self.told[2:]]
        self.assertEqual(words, [f"1 done; 2 done; 3 not done; 4 not done. {UNSEEN}", "1 done.", "1 done; 2 done."])
        self.assertEqual([row["actions"] for row in self.rows("left out")], [[COMMIT, press("R")]])
        self.assertEqual(sum(len(row["actions"]) for row in self.rows("left out")) + len(self.rows("input")), 7)
        self.assertEqual(self.program.done, [press("U"), PREVIEW, PREVIEW, press("F"), press("D")])  # and nothing left out comes later

    def test_no_key_stays_down_and_no_action_is_cut_in_two(self):
        hold, let = HOLD[0], HOLD[2]
        self.play(self.unit(), act(hold, PREVIEW, let))
        self.assertEqual(self.told[2][1].split("\n")[0], f"1 done; 2 done; 3 not done. {UNSEEN}")
        self.assertEqual((self.program.down, [event[:3] for row in self.rows("let go") for event in row["events"]]), ([], [["key", "Shift", False]]))
        self.setUp()
        drag = {"do": "drag", "x": 0, "y": 0, "to_x": 90, "to_y": 90}
        unit = self.unit()
        real = self.program.do

        def do(action, until):  # the preview comes up in the middle of the drag
            self.program.coming.append(self.clock.monotonic())
            return real(action, until)
        self.program.do = do
        self.play(unit, act(drag, press("U")))
        self.assertEqual([len(row["events"]) for row in self.rows("became")], [len(window.events(drag))])
        self.assertEqual(self.program.done, [drag])

    def test_k2_r1_02_a_preview_that_comes_while_an_action_is_prepared_is_seen_first(self):
        """The unit on window.Window: the clipboard takes two seconds, and in them a preview comes up. Its commit is another decision."""
        for actions, words in (([COMMIT], "1 not done."), ([COMMIT, press("U")], "1 not done; 2 not done."), ([click()], "1 not done.")):
            with self.subTest(actions):
                self.setUp()
                unit, api, count = self.unit(), fakes.Windows(), self.folder / "previews"
                (self.folder / "ready.json").write_text(json.dumps(fakes.READY), encoding="utf-8")
                count.write_bytes(b"")
                api.pixels = [Windows.drawn(1)]
                unit.window = window.Window(lambda: (["game.exe"], {}, self.folder, self.folder / "ready.json"), api, self.clock)
                api.faults = {"empty clipboard 2": lambda: (self.clock.sleep(2), count.write_bytes(b"1\n")) and None}  # the first one is the start's

                def talk():
                    self.told = [unit.begin(), self.answer(unit, act(*actions))]
                    self.assertEqual([one for one in api.log if one[0] in ("move", "button", "key")], [])
                    api.pixels = [Windows.drawn(2)]  # what the commit brings
                    self.told.append(self.answer(unit, act(COMMIT)))
                    raise Stop("finish")
                result = unit.played(talk)
                self.assertEqual(result["reason"], "finish", result)
                self.assertEqual([said[-1].split("\n")[0] for said in self.told[1:]], [f"{words} {UNSEEN}", "1 done."])
                self.assertEqual([one[:3] for one in api.log if one[0] == "key"], [("key", "Enter", True), ("key", "Enter", False)])
                self.assertEqual([row["on"]["previews"] for row in self.rows("decision")], [0, 1])
                self.assertEqual([row["actions"] for row in self.rows("left out")], [actions[1:]] if actions[1:] else [])
                self.assertEqual([(row["outcome"], len(row["events"])) for row in self.rows("became")], [(NOTHING, 0), (DONE, 2)])
                self.assertNotIn("the first surprise", unit.moments)

    def test_a_program_that_does_not_count_its_previews_is_not_played(self):
        unit = self.unit()
        self.program.silent = True
        self.ends(self.play(unit, act(press("U"))), "incomplete evidence")
        self.assertEqual((self.rows("seen", "told"), self.program.done), ([], []))

    def test_the_count_begins_again_with_the_program(self):
        said, turns = self.told_of(act(PREVIEW), act(CLOSE), act(COMMIT, press("U")), act(PREVIEW, COMMIT), task="M4")
        self.assertEqual(said, ["1 done.", "1 done. The program closed and is open again.", "1 done; 2 done.", f"1 done; 2 not done. {UNSEEN}"])
        self.assertEqual(turns, ["U"])

    def chain(self):
        """Every decision names the message with the last picture before it, and that message its look."""
        rows, seen, told = {row["n"]: row for row in self.rows()}, None, None
        for row in rows.values():
            if row["kind"] == "seen":
                seen = row
            elif row["kind"] == "told" and row["frame"]:
                self.assertEqual((row["seen"], row["frame"]), (seen["n"], seen["frame"]))
                told = row
            elif row["kind"] == "decision":
                self.assertEqual(row["on"], {"told": told["n"], "seen": told["seen"], "frame": told["frame"], "previews": rows[told["seen"]]["previews"]})
        return rows

    def test_every_decision_names_the_picture_that_it_followed(self):
        """J4_finish_only: what only the look of `finish` shows was given to nobody, and the record says so."""
        unit = self.unit()

        def talk():
            unit.begin()
            for turn in (act(PREVIEW), [], act(click(5_000, 0))):
                self.answer(unit, turn)
            self.program.coming.append(self.clock.monotonic() + 1)
            self.clock.sleep(2)
            self.answer(unit, finish("I see a second one."))
        unit.played(talk)
        rows = self.chain()
        last = [row for row in rows.values() if row["kind"] == "seen"][-1]
        decided = [row["on"] for row in rows.values() if row["kind"] == "decision"]
        self.assertEqual(([on["previews"] for on in decided], last["previews"]), ([0, 1, 1, 1], 2))
        self.assertNotIn(last["n"], [row["seen"] for row in rows.values() if row["kind"] == "told"])


class Feel(Case):
    """How the program feels (docs/progress/1.0/k2-first-feel.md): what the driver hands out about it, takes back and can measure."""
    TEXT = (ROOT / "docs" / "progress" / "1.0" / "k2-first-feel.md").read_text(encoding="utf-8")

    @staticmethod
    def solver(*reports):
        """A solver that finds everything fine, and answers the form with these."""
        reports = iter(reports)
        return lambda message: next(reports) if "JSON object" in message[-1] else "It was fine."

    def test_the_data_is_what_the_text_the_tasks_and_the_prompts_say(self):
        levels = {}
        for people in feel.FEEL["people"]:
            self.assertIn(people["person"], self.TEXT)
            for asks in people["asks"]:
                self.assertIn(asks, self.TEXT)
            levels |= dict.fromkeys(people["units"], people["level"])
        self.assertEqual(levels, {name: task["level"] for name, task in TASK.items()} | {"ES": "ES", "EJ": "EJ"})
        asked = check.marked(driver.MESSAGES, "questions")
        self.assertEqual(re.findall(r"[A-Z][^.?]*\?", asked), feel.FEEL["questions"])
        for moment in feel.FEEL["moments"]:
            self.assertIn(moment["when"].removeprefix("after the free time") or "after the entry", self.TEXT)
        form = check.marked(driver.MESSAGES, "report")
        for part, wanted in feel.FORM.items():
            self.assertIn(f"`{part}` holds at most {wanted['most']} ", form)
            for name, kind in wanted["fields"].items():
                self.assertIn(f"`{name}`", form)
                self.assertTrue(all(f'"{word}"' in form for word in kind if isinstance(kind, list)))
        self.assertEqual({one["name"] for one in feel.FEEL["measures"] if one["from"] == "driver"}, set(feel.measures([{"kind": "x", "n": 1}])))
        self.assertTrue(all(one["needs"] for one in feel.FEEL["measures"] if one["from"] == "recorder"))

    def test_the_form_comes_last_and_its_answer_is_kept(self):
        turns = act(press("U")), act(click(5_000, 0)), finish()
        result = self.play(self.unit(), *turns, ask=self.solver(f"Here it is:\n```json\n{fakes.REPORT}\n```"))
        self.assertEqual((result["class"], result["report"]), ("finished", True))
        self.assertEqual([row["moment"] for row in self.rows("question")], [moment["name"] for moment in feel.FEEL["moments"][1:]])
        self.assertEqual([(row["report"], row["faults"]) for row in self.rows("report")], [(json.loads(fakes.REPORT), [])])
        found = feel.read(self.folder / "evidence")
        self.assertEqual((found["report"], [one["moment"] for one in found["answers"]]), (json.loads(fakes.REPORT), ["the first turn", "the first surprise", "the task"]))
        self.assertEqual(set(found["measures"]) | set(found["missing"]), {one["name"] for one in feel.FEEL["measures"]})
        self.assertNotIn("slowed", json.dumps(feel.read(self.folder / "evidence", blind=True)))

    def test_an_answer_that_is_not_the_form_is_asked_for_once_more(self):
        bad = json.loads(fakes.REPORT)
        bad["suggestions"][0]["feels"] = SECRET
        for answers, taken, rows in (((SECRET, fakes.REPORT), True, 2), ((json.dumps(bad), SECRET), False, 2)):
            with self.subTest(taken=taken):
                self.setUp()
                result = self.play(self.unit(), finish(), ask=self.solver(*answers))
                self.assertEqual((result["class"], result["reason"], result["report"]), ("finished", "finish", taken))  # it changes no end
                self.assertEqual(len(self.rows("report")), rows)
                again = self.rows("question")[-1]["text"]
                self.assertRegex(again, "^That is not the form yet: .+\\. Answer once more")
                self.assertNotIn(SECRET, again + json.dumps([row["faults"] for row in self.rows("report")]))

    def test_what_keeps_an_answer_from_being_the_form(self):
        good = json.loads(fakes.REPORT)
        one, keep = good["suggestions"][0], good["keep"][0]
        cases = (("[1]", "no JSON object"), ("{", "no JSON object"), ("{" * 100_000 + "}", "no JSON object"), ("{}", "other parts than"),
                 (good | {"suggestions": [one] * 11}, "no list of at most 10"), (good | {"suggestions": {}}, "no list"), (good | {"keep": ["x"]}, "other fields than"),
                 (good | {"keep": [keep | {"why": " "}]}, "`why` in number 1 of `keep` is not a text"), (good | {"suggestions": [one | {"gives_up": 1}]}, "yes or no"),
                 (good | {"suggestions": [one, one | {"feels": "angry"}]}, "`feels` in number 2 of `suggestions` is not one of its words"),
                 (good | {"suggestions": [one | {"size": "huge"}]}, "`size` in number 1 of `suggestions` is not one of its words"),
                 (good | {"suggestions": [one | {"rule": ""}]}, "`rule` in number 1 of `suggestions` is not a text"),
                 (good | {"suggestions": [{name: one[name] for name in one if name != "rule"}]}, "other fields than"),
                 (good | {"broken": good["broken"] * 21}, "`broken` is no list of at most 20"), (good | {"broken": [keep]}, "other fields than"),
                 ({name: good[name] for name in ("suggestions", "keep")}, "other parts than suggestions, broken, keep"))
        for answer, words in cases:
            report, faults = feel.taken(answer if isinstance(answer, str) else json.dumps(answer))
            self.assertEqual((report, len(faults)), (None, 1), words)
            self.assertIn(words, faults[0])
        self.assertEqual(feel.taken('{"suggestions": [], "broken": [], "keep": []}'), ({"suggestions": [], "broken": [], "keep": []}, []))

    def test_a_report_that_never_comes_changes_nothing_else(self):
        def ask(message):
            if "JSON object" in message[-1]:
                raise Stop("no reply", "to a question")
            return "It was fine."
        result = self.play(self.unit(), finish(), ask=ask)
        self.assertEqual((result["class"], result["reason"], result["report"], self.rows("report")), ("finished", "finish", False, []))
        self.setUp()
        result = self.play(self.unit(faults={"see 1": Stop("lost focus")}), finish(), ask=ask)
        self.assertEqual((result["class"], result["report"]), ("infrastructure", None))  # nobody played, so nobody is asked

    def test_the_measures_that_the_driver_can_take(self):
        unit = self.unit()
        self.play(unit, act(click()), act(click(5_000, 0)), act(click(), {"do": "wait", "ms": 1_000}, press("U"), click(), press("R")), act(press("F")), finish())
        found = feel.measures(self.rows())
        self.assertEqual(found["first turn"] | {"seconds": 0}, {"seconds": 0, "decisions": 3, "actions": 6})
        self.assertAlmostEqual(found["first turn"]["seconds"], 1 + 1 + 4 * driver.SETTLE, places=2)  # a look, the wait, and the time between the actions
        self.assertEqual(found["answer"], {"middle": 0.1, "longest": 0.1, "of": 5})
        self.assertEqual(found["wrong tries"], {"lists refused": 1, "actions not done": 0, "lists without a change": 1})
        self.assertEqual(found["hand changes"], {"times": 3, "actions": 6})
        self.assertEqual(feel.measures([])["first turn"], {"seconds": None, "decisions": None, "actions": None})

    def test_the_command_line(self):
        self.play(self.unit(), act(press("U")), finish(), ask=self.solver(fakes.REPORT))
        (self.folder / "mine.json").write_text(fakes.REPORT, encoding="utf-8")
        (self.folder / "none.json").write_text("I liked it.", encoding="utf-8")
        for argv, code, words in ((["form"], 0, "One last thing"), (["take", str(self.folder / "mine.json")], 0, "it fits"),
                                  (["take", str(self.folder / "none.json")], 1, "no JSON object"), (["read", str(self.folder / "evidence")], 0, "slowed"),
                                  (["read", str(self.folder / "evidence"), "--blind"], 0, "left out"), (["read"], 2, "read EVIDENCE")):
            with contextlib.redirect_stdout(io.StringIO()) as said:
                self.assertEqual(feel.main(argv), code)
            self.assertIn(words, said.getvalue())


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
        first, second = (record.Evidence(self.folder / "evidence", self.world, self.folder / "mark.json") for _ in range(2))
        first.put("began")
        self.assertRaises((record.Damaged, FileExistsError), second.put, "began")

    def test_r3_07_a_journal_only_grows(self):
        for change, damaged in ((lambda data: data[:-1], True), (lambda data: b"", True), (lambda data: data.replace(b"U", b"R", 1), True),
                                (lambda data: data + data[:20], False)):
            self.setUp()
            unit = self.unit()

            def talk():
                unit.begin()
                self.answer(unit, act(press("U"), press("R")))
                self.program.journal.write_bytes(change(self.program.journal.read_bytes()))
                self.answer(unit, finish())
            self.ends(unit.played(talk), "damaged evidence" if damaged else "finish", None if damaged else "finished")
        size, digest = self.rows("sealed")[0]["journal"]  # a torn record at the end is none, as for the program itself
        data = self.program.journal.read_bytes()
        self.assertEqual((size, digest), (record.whole(data), record.sha(data[:size])))
        self.assertLess(size, len(data))

    def test_r4_05_no_evidence_goes_on_with_a_part_missing(self):
        folder, mark = self.folder / "evidence", self.folder / "units" / "unit.json"

        def paused(times=3):
            self.setUp()
            for _ in range(times):
                rest = iter([False, True])
                self.ends(self.play(self.unit(long=True, rest=lambda: next(rest)), act(press("U"))), "paused")
            return self.folder / "evidence", self.folder / "units" / "unit.json"

        def cut(path, lines):
            path.write_bytes(b"".join(path.read_bytes().splitlines(keepends=True)[:-lines]))
        for change in (lambda: (folder / "log-2.jsonl").unlink(), lambda: (folder / "log-3.jsonl").unlink(), lambda: cut(folder / "log-3.jsonl", 1),
                       lambda: cut(folder / "log-3.jsonl", 4), lambda: next((folder / "frames").iterdir()).unlink(),
                       lambda: next((folder / "frames").iterdir()).write_bytes(b"x"), lambda: mark.unlink(), lambda: mark.write_text("{}"),
                       lambda: mark.write_text('{"rows": 1, "head": "x"}'), lambda: mark.write_text('{"rows": 0, "head": ""}'),
                       lambda: [path.unlink() for path in folder.glob("*.jsonl")]):
            folder, mark = paused()
            change()
            with self.assertRaises(record.Damaged):
                self.unit(long=True)
        folder, mark = paused(1)
        self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")
        # The mark of a row whose writer died before it wrote the mark, and what the ledger holds of an evidence.
        folder, mark = paused(1)
        rows, head, _ = record.read(folder)
        mark.write_text(json.dumps({"rows": len(rows) - 1, "head": rows[-1]["before"]}))
        record.Evidence(folder, self.world, mark, [len(rows) - 5, rows[-5]["before"]])
        for held in ([len(rows) - 1, "x"], [len(rows), head], [len(rows) + 3, "x"], [5, "x"]):
            self.assertRaises(record.Damaged, record.Evidence, folder, self.world, mark, held)


class Pauses(Case):
    """What must never happen when somebody goes on after a pause, a death or a restart (driver.Before has the same list):
    1 a client or the program starts after a stop that the rows of the last driver tell of, wherever they tell it (K2-R1-03);
    2 a unit goes on in files, or beside a private record, that are not as they were sealed (K2-R1-03, 04);
    3 a whole reply on the disk costs no decision, or two, or somebody gets a third silent turn (K2-R1-06);
    4 how late somebody starts again changes what the unit has left (K2-R1-07);
    5 what a dead driver left half copied keeps the unit from going on, or somebody plays in it (K2-R1-08)."""

    def killed(self, after, *turns, talk=None, **more):
        """A long unit whose driver dies right after the row of this kind, or the last of these kinds, is on the disk. By itself it rests
        after its first action."""
        kinds = [after] if isinstance(after, str) else list(after)
        unit = self.unit(long=True, **{"rest": lambda: bool(self.program.done)} | more)
        real = unit.evidence.put

        def put(kind, **fields):
            head = real(kind, **fields)
            if kind == kinds[0]:
                kinds.pop(0)
                if not kinds:
                    self.die()
            return head
        unit.evidence.put = put
        with self.assertRaises(Died):
            unit.played(lambda: talk(unit)) if talk else self.play(unit, *turns or (act(press("U")),))

    def over(self, reason, note=""):
        """The unit has ended for this, and its next driver opens nothing, whatever else it finds."""
        unit = self.unit(long=True)
        result = self.play(unit, finish())
        self.assertIn(reason, [result["reason"], *(one for one, _ in result["also"])], result)
        self.assertNotEqual(result["class"], "paused")
        self.assertIn(note, json.dumps(result))
        self.assertEqual((self.program.calls, len(self.told)), (["neutral", "close"], 1))
        self.assertRaisesRegex(Stop, "the unit has ended", self.unit, long=True)
        return result

    def test_k2_r1_03_what_went_wrong_as_a_pause_began_ends_nothing(self):
        """The first `end` is only what was known before the keys were let go and the program was closed. None of the rest is an end of a long unit."""
        crash, killed, unsaved = {"code": 3, "ended": False}, {"code": 1, "ended": True}, {"code": 4, "ended": False}
        for faults, kinds in (
                ({"close 1": crash}, ("closed", "sealed")), ({"close 1": killed}, ("closed", "sealed")),
                ({"close 1": Stop("program still runs")}, ("sealed",)), ({"close 1": OSError()}, ("sealed",)),
                ({"neutral 3": ["Shift"]}, ("let go", "closed", "sealed")), ({"neutral 3": Stop("keys still down")}, ("let go",)),
                ({"close 1": unsaved}, ("closed", "sealed")), ({}, ("end", "closed", "sealed"))):
            for kind in kinds:
                with self.subTest(faults=faults, kind=kind):
                    self.setUp()
                    self.killed(("end", kind) if kind != "end" else kind, faults=faults)
                    self.assertEqual((self.rows("end")[0]["class"], self.rows()[-1]["kind"]), ("paused", kind))
                    self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

    def test_k2_r1_03_a_fault_without_an_end_counts_too(self):
        """The driver died between the row that shows the fault and the `end` that would have named it."""
        def gone(code):
            def exits():
                self.program.running, self.program.code = False, code
                return DONE
            return exits
        for kind, more, reason in (("opened", {"ready": {"build": "c" * 64}}, "wrong identity"), ("opened", {"ready": {"sample": True}}, "sample data"),
                                   ("exit", {"faults": {"do 1": gone(3)}}, "crash"), ("exit", {"faults": {"do 1": gone(4)}}, "closed over unsaved text"),
                                   ("exit", {"faults": {"do 1": gone(0)}}, "the solver closed the program"), ("let go", {"faults": {"neutral 2": ["Shift"]}}, "keys still down")):
            with self.subTest(kind, reason=reason):
                self.setUp()
                self.killed(kind, **more)
                self.assertEqual(self.rows("end"), [])
                if reason in driver.OVER:
                    self.over(reason)
                else:
                    self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

    def test_k2_r1_03_a_client_that_is_another_one_in_a_question_ends_nothing(self):
        def ask(message):
            raise Stop("channel failure", "the client is another one")
        unit = self.unit(long=True, rest=lambda: bool(self.program.done))
        real = unit.evidence.put
        unit.evidence.put = lambda kind, **fields: (real(kind, **fields), kind == "no answer" and self.die())[0]
        self.assertRaises(Died, self.play, unit, act(press("U")), ask=ask)
        self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

    def meddled(self):
        """The next driver sees it before anybody plays, and writes nothing down."""
        rows = len(self.rows())
        self.assertRaisesRegex(Stop, "somebody changed the program's files during the pause", self.unit, long=True)
        self.assertEqual(len(self.rows()), rows)

    def test_k2_r1_03_a_seal_is_compared_whenever_there_is_one(self):
        def begins():
            self.setUp()
            layout("the program's own")

        def layout(text="somebody else's"):
            (self.world / "session").mkdir(parents=True, exist_ok=True)
            (self.world / "session" / "layout").write_text(text)
        stray = lambda: (self.world / "session" / "turned-up").write_text("nobody's")
        for kinds in (("sealed",), ("sealed", "question"), ("result",), ("result", "began")):
            for changes in (None, stray, layout):
                with self.subTest(kinds, changes=changes and changes.__name__):
                    begins()
                    if len(kinds) == 1:
                        self.killed(kinds)
                    elif kinds == ("sealed", "question"):
                        unit = self.unit(long=True, rest=lambda: bool(self.program.done))
                        self.assertRaises(Died, self.play, unit, act(press("U")), ask=lambda message: self.die())
                    else:
                        self.killed("result")
                        self.killed("began")
                    self.assertEqual(self.rows()[-1]["kind"], kinds[-1])
                    if changes is layout:
                        layout()
                        self.meddled()
                        continue
                    if changes:  # a file that turned up is none of the program's: it is laid aside before the program could read it, and says nothing
                        stray()
                    self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")
                    self.assertFalse((self.world / "session" / "turned-up").exists())
                    self.assertEqual([path.read_text() for path in (self.folder / "strays").rglob("turned-up")], ["nobody's"] if changes else [])
        begins()  # the events folder predates the launch and proves nothing about who wrote a file
        self.killed("result")
        self.killed("began")
        (self.world / "events" / "2").mkdir(parents=True)
        layout()
        self.meddled()
        for kind in ("opening", "opened"):  # but the next driver had started the program, and died before it could say more: the files are the program's
            with self.subTest(kind):
                begins()
                self.killed("result")
                self.killed(kind)
                layout()
                self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

    def test_k2_r1_06_a_whole_reply_without_its_decision_is_one(self):
        def dies(turn, before=()):
            """The driver dies between the row of this reply and that of its decision."""
            def talk(unit):
                unit.note("reply", reply=fakes.reply([], next(NUMBERS)))  # to the greeting, which is no part of the unit
                unit.begin()
                for one in before:
                    self.answer(unit, one)
                unit.note("reply", reply=fakes.reply(turn, next(NUMBERS), "mcp__k2__"))
                self.die()
            self.setUp()
            self.assertRaises(Died, self.unit(long=True).played, lambda: talk(self.current))
        real = self.unit

        def unit(*given, **more):
            self.current = real(*given, **more)
            return self.current
        self.unit = unit
        for turn, quiet in (([], 1), ([act(press("U"))], 0), ("cut", 0), ("broken", 0)):
            with self.subTest(turn=turn):
                dies(turn)
                for _ in range(2):  # once, however often somebody begins again
                    unit = self.unit(long=True)
                    self.assertEqual((unit.used, unit.quiet), ({"decisions": 1, "actions": 0}, quiet))
                    self.assertRaises(Died, unit.played, self.die)
                result = self.play(self.unit(long=True), act(press("R")), finish())
                self.ends(result, "finish", "finished")
                self.assertEqual((result["used"], self.program.turns()), ({"decisions": 3, "actions": 1}, ["R"]))
        dies([], [[], act(press("U"))])  # a decision has its row, and is no second one
        self.assertEqual((self.unit(long=True).used["decisions"], self.current.quiet), (3, 1))
        for turn in ("refusal", {"stop_reason": "tool_use", "content": []}):  # none that could be counted, and no end
            dies(turn)
            result = self.play(self.unit(long=True), finish())
            self.ends(result, "finish", "finished")
            self.assertEqual(result["used"]["decisions"], 1)
        self.setUp()  # a person's second Ctrl+C between the two rows
        talk = lambda: (self.current.begin(), self.current.note("reply", reply=fakes.reply([], next(NUMBERS))), (_ for _ in ()).throw(KeyboardInterrupt()))
        self.ends(self.unit(long=True).played(talk), "interrupted", "paused")
        self.assertEqual(self.unit(long=True).used["decisions"], 1)

    def test_k2_r1_06_two_silent_decisions_are_final_after_a_restart_too(self):
        self.killed(("decision", "decision"), [], [])
        self.assertEqual(self.over("two replies without a call")["used"]["decisions"], 2)
        self.setUp()  # the second one has no decision yet

        def talk(unit):
            unit.begin()
            self.answer(unit, [])
            unit.note("reply", reply=fakes.reply([], next(NUMBERS)))
        self.killed(("decision", "reply"), talk=talk)
        self.assertEqual(self.over("two replies without a call")["used"]["decisions"], 2)

    def test_k2_r1_07_a_death_costs_the_same_however_late_somebody_starts_again(self):
        found = set()
        for delay in (0, 10, 300, 10**6):
            self.setUp()
            self.killed("became")
            self.clock.sleep(delay)
            found.add(self.unit(long=True).seconds() - self.rows()[-1]["active"])
        self.assertEqual(found, {driver.ACTION})
        for kinds in ("began", "opened", ("end", "closed")):  # no time ran before the first picture was told, nor after the end
            self.setUp()
            self.killed(kinds)
            self.clock.sleep(300)
            self.assertEqual(self.unit(long=True).seconds(), self.rows()[-1]["active"])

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
        self.assertRaisesRegex(Stop, "the unit has ended", self.unit)
        self.setUp()
        unit = self.unit(long=True)
        self.play(unit, ["note", {"text": "x" * driver.NOTE}], ["note", {"text": "x" * (driver.NOTE + 1)}])
        self.assertEqual((unit.refused, len(self.rows("note"))), (1, 1))

    def test_a_long_unit_takes_a_new_conversation_in_good_time(self):
        with mock.patch.object(driver, "TALK", 4), mock.patch.object(driver, "NEAR", 2):
            first = self.unit(long=True)
            self.ends(self.play(first, *[act(press("U"))] * 6), "paused", "paused")
            self.assertEqual((first.used["decisions"], self.program.turns()), (4, ["U"] * 4))
            said = [row["text"] for row in self.rows("told")]
            self.assertEqual(["Decisions left in this conversation" in text for text in said], [False, False, True, True])
            self.assertTrue(said[-1].endswith("\nDecisions left in this conversation: 1. The work goes on in a new one, with your last note."))
            again = self.unit(long=True)
            self.ends(self.play(again, act(press("U")), finish()), "finish", "finished")
            self.assertEqual(again.used["decisions"], 6)  # the unit's own count goes on, and only that of the conversation begins anew
            self.setUp()
            self.ends(self.play(self.unit(), *[act(press("U"))] * 6, finish()), "finish", "finished")  # a short unit has one conversation

    def test_the_four_ends_of_a_long_unit(self):
        """Written out here, so that no reason comes to them or leaves them by itself."""
        self.assertEqual(driver.OVER, {"finish", "two replies without a call", "decisions used up", "actions used up", "minutes used up", "damaged evidence", "wrong identity", "sample data"})
        self.assertLessEqual(driver.OVER, set(driver.REASONS))

    def test_what_a_pause_may_follow(self):
        for reason in driver.REASONS:
            self.setUp()
            result = self.play(self.unit(long=True, faults={"do 1": Stop(reason)}), act(press("U")))
            if reason in driver.OVER:
                self.ends(result, reason)
                self.assertRaisesRegex(Stop, "the unit has ended", self.unit, long=True)
                continue
            self.ends(result, "no answer from the program" if reason == "crash" else reason, "paused")
            self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")
            self.setUp()  # and so if more went wrong with it
            result = self.play(self.unit(long=True, faults={"do 1": Stop(reason), "close 1": {"code": 3, "ended": False}}), act(press("U")))
            self.assertEqual((result["class"], "no answer from the program" in [result["reason"], *(one for one, _ in result["also"])]), ("paused", True))
            self.ends(self.play(self.unit(long=True), finish()), "finish", "finished")

    def test_a_unit_goes_on_only_as_it_began(self):
        def paused():
            self.setUp()
            (self.world / "session").mkdir(parents=True)
            (self.world / "session" / "layout").write_text("the program's own")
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
        """K2-P4-11, R4-04: before and after each call of the window and each write, between an input and its effect, and in the
        middle of the end. A long unit goes on: the solver looks and does what is missing, and the driver repeats nothing. If its end
        was written already, and for every other unit, the next driver writes the one end that is missing."""
        goal = ["U", "R"]

        def solve(unit):
            answer = unit.begin()
            while True:
                turns = fakes.shown(answer[0]).split()
                answer = self.answer(unit, finish() if turns == goal else act(press(goal[len(turns)])))

        def dying(step, long):
            """Runs the unit with a driver that dies at this step, and answers whether it did."""
            count = itertools.count(1)

            def mortal(real):
                def call(*given, **fields):
                    if next(count) == step:
                        self.die()
                    answer = real(*given, **fields)
                    if next(count) == step:
                        self.die()
                    return answer
                return call
            unit = self.unit(long=long)
            for owner, names in ((self.program, ("open", "see", "do", "neutral", "close")), (unit.evidence, ("put", "frame", "files"))):
                for name in names:
                    setattr(owner, name, mortal(getattr(owner, name)))
            try:
                with mock.patch.object(spend, "replaced", mortal(spend.replaced)):
                    self.result = unit.played(lambda: solve(unit))
            except Died:
                return True
            finally:
                self.programs.append(self.program)
            return False
        for long in (True, False):
            steps, unknown, died = 0, 0, 0
            for step in itertools.count(1):
                self.setUp()
                self.programs = []
                if not dying(step, long):
                    break
                steps += 1
                complete = bool(self.rows("result"))
                if long and step % 3 == 0 and not complete:  # some die twice
                    dying(step // 2, long)
                rows, turns = self.rows(), self.program.turns()
                if not self.rows("result"):
                    self.assertFalse(dying(0, long))
                self.assertRaisesRegex(Stop, "the unit has ended", self.unit, long=long)  # it has one end, whoever starts again
                result = self.rows("result")
                self.assertEqual(len(result), 1)
                if any(row["kind"] == "end" and row["reason"] == "finish" for row in rows) or not long and rows:
                    self.assertEqual(result[0]["reason"], "finish" if long or complete else "driver died", step)
                    self.assertEqual(self.program.turns(), turns)  # nothing in it went on
                else:
                    self.assertEqual((result[0]["reason"], self.program.turns()), ("finish", goal), step)
                died += result[0]["reason"] == "driver died"
                self.assertLessEqual(sum(program.calls.count("do") for program in self.programs), len(self.rows("input")))
                unknown += any(row["unknown"] for row in self.rows("began"))
            self.assertGreater(steps, 100)
            self.assertGreater(unknown if long else died, 6)

    def test_r4_04_what_stopped_the_run_is_not_lost_with_the_driver(self):
        for reason in sorted(RUN_STOPS - {"interrupted", "driver died"}) + ["finish", "crash", "interrupted"]:
            for long in (False, True):
                with self.subTest(reason, long=long):
                    self.setUp()
                    unit = self.unit(long=long, faults={"do 1": Stop(reason), "neutral 2": self.die})
                    self.assertRaises(Died, self.play, unit, act(press("U")))
                    self.assertEqual(self.rows()[-1]["kind"], "end")  # before anything else happened
                    unit = self.unit(long=long)
                    if long and reason not in driver.OVER:  # a pause goes on
                        self.ends(self.play(unit, finish()), "finish", "finished")
                        continue
                    result = self.play(unit, finish())
                    self.ends(result, reason if long or reason in RUN_STOPS else "driver died")
                    self.assertIn(reason, [result["reason"], *(one for one, _ in result["also"])])
                    self.assertEqual(self.program.calls, ["neutral", "close"])  # nothing was opened again
        self.setUp()  # a request had left: only the ledger can say what it costs
        unit = self.unit()
        unit.evidence.put("began", active=0)
        unit.evidence.put("sent", active=0)
        self.assertIn("only the ledger knows", self.play(self.unit())["note"])

    def test_r4_16_a_break_changes_neither_silence_nor_time(self):
        def rests(*turns):
            rest = iter([False] * len(turns) + [True])
            self.setUp()
            self.ends(self.play(self.unit(long=True, rest=lambda: next(rest)), *turns), "paused")
            self.clock.sleep(10**5)
            return self.unit(long=True)
        self.ends(self.play(rests([]), []), "two replies without a call")
        self.ends(self.play(rests([], act(press("U"))), [], finish()), "finish", "finished")
        self.ends(self.play(rests([], "cut"), [], finish()), "finish", "finished")
        # A death counts as one minute after the last row, because nobody knows when it came; a pause counts nothing.
        for waited, counted in ((40, 60), (10**5, 60)):
            self.setUp()
            unit = self.unit(long=True)

            def talk():
                unit.begin()
                self.answer(unit, act(press("U")))
                self.clock.sleep(waited)
                self.die()
            self.assertRaises(Died, unit.played, talk)
            last = self.rows()[-1]["active"]
            self.assertEqual(self.unit(long=True).seconds(), last + counted)
            self.assertEqual(self.unit(long=True).seconds(), last + counted)  # once, however often one looks
        self.assertEqual(rests().seconds(), 0)
        self.setUp()  # near the end of the time nothing goes on
        unit = self.unit(long=True, limits={"minutes": 1})
        self.assertRaises(Died, unit.played, lambda: (unit.begin(), self.clock.sleep(1000), self.die()))
        self.ends(self.play(self.unit(long=True, limits={"minutes": 1}), finish()), "minutes used up")

    def test_what_a_cut_off_write_left_is_named_and_not_read(self):
        with self.assertRaises(Died):
            unit = self.unit(long=True)
            self.program.faults = {"do 1": self.die}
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
        for path in (self.world, *self.world.rglob("*")):  # nothing says when, or in which order, it was made
            self.assertEqual(path.stat().st_mtime, surroundings.TIME, path)
            if sys.platform == "win32":
                self.assertEqual(path.stat().st_birthtime, surroundings.TIME, path)
        with self.assertRaisesRegex(Stop, "not empty"):
            surroundings.prepare(self.world, made, state)
        for bad in ({}, {"files_digest": "0" * 64}):
            with self.assertRaisesRegex(Stop, "not the one of its record"):
                surroundings.prepare(self.folder / "other", made, bad)
        (made / "files").mkdir()
        (made / "files" / "one.json").write_text("{}")
        overlay = self.folder / "overlay"
        overlay.mkdir()
        (overlay / "overlay.json").write_text("{}")
        surroundings.prepare(self.folder / "other", made, {"files_digest": fixtures.digest(made)}, overlay)
        self.assertEqual([(self.folder / "other" / name).read_text() for name in ("files/one.json", "overlay/overlay.json")], ["{}"] * 2)

    def test_a_sign_in_brings_no_setting(self):
        login = self.folder / "login"
        self.assertRaisesRegex(Stop, "not there", surroundings.signed, login)
        login.mkdir()
        (login / ".credentials.json").write_text("not looked at")
        surroundings.signed(login)
        for name in surroundings.SETTINGS:
            (login / name).write_text("{}")
            self.assertRaisesRegex(Stop, re.escape(name), surroundings.signed, login)
            (login / name).unlink()

    def test_a_short_name_counts_where_it_stands_by_itself(self):
        program = self.folder / "short"
        program.mkdir()
        for data, found in ((b"canvasitemmaterial", 0), (b"on TEMM: ok", 1), (b"c:/temm", 1), (b"systemmax temm_1", 1), (b"temmx xtemm", 0),
                            ("itemmax".encode("utf-16-le"), 0), ("at temm.".encode("utf-16-le"), 1), (b"temm", 1)):
            (program / "a.dll").write_bytes(data)
            with self.subTest(data):
                self.assertEqual(len(surroundings.Search(["TEMM"], program, {}).first), found)

    def test_a_short_name_counts_where_a_word_begins_inside_of_a_longer_one(self):
        """At a digit, and at a capital behind a small letter: temm7, myTemmFolder. In a name of three letters or of hexadecimal digits alone
        that would be chance, in packed data and in digests, and a hit ends the whole run."""
        program = self.folder / "joined"
        program.mkdir()
        for text, data, found in (("TEMM", b"c:/temm7/x", 1), ("TEMM", b"7temm", 1), ("TEMM", b"github.com/TemmWorks/x", 1), ("temm", b"ofTemm", 1),
                                  ("temm", b"ofTemmWorks", 1), ("TEMM", "ofTemm7".encode("utf-16-le"), 1), ("temm", b"mytemmfolder", 0), ("temm", b"ITEMMAX", 0),
                                  ("temm", b"Itemmax", 0), ("temm", "ofTemmel".encode("utf-16-le"), 0), ("Jos\u00e9", "7Jos\u00e97".encode(), 1),
                                  ("FACE", b"00face77", 0), ("FACE", b"in FaceWorks", 0), ("FACE", b"a face.", 1), ("leo", b"x7Leo7", 0), ("leo", b"by Leo.", 1)):
            (program / "a.dll").write_bytes(data)
            with self.subTest(data):
                self.assertEqual(len(surroundings.Search([text], program, {}).first), found)

    def test_the_search_finds_a_private_text_wherever_it_stands(self):
        listed, program = self.folder / "private.txt", self.folder / "program"
        listed.write_text(f"{SECRET}\nX:\\work\\Secret Project\n", encoding="utf-8")
        texts = surroundings.private(listed, self.MACHINE)
        self.assertLessEqual({"ada", "ENGINE-1", "C:\\Users\\ada", SECRET, "X:\\work\\Secret Project", str(Path.home()), str(ROOT)}, set(texts))
        texts = [SECRET, "X:\\work\\Secret Project", "Zo\u00eb"]
        program.mkdir()
        (self.world / "session").mkdir(parents=True)
        (program / "game.exe").write_bytes(b"\0" * 100)

        def search(command=(), given=None, **added):
            with mock.patch.object(surroundings.os, "environ", self.MACHINE):
                return surroundings.Search(texts, program, given or {}).at(self.world, list(command), added, {})()
        self.assertEqual(search(["game.exe"], NAME="x"), [])
        for data in (b"by ada lovelace.", SECRET.encode("utf-16-le"), b'"X:\\\\work\\\\Secret Project\\\\x"', b"file:///x:/work/secret project/x",
                     b"by Zo\\u00eb", "Zo\u00eb".encode()):
            for place in (self.world / "session" / "layout", program / "data.pck"):
                place.write_bytes(b"\1" + data)
                found = search()
                self.assertEqual(len(found), 1, data)
                self.assertRegex(found[0], r"^(session/layout|data\.pck) holds private text [123]$")
                place.unlink()
        (self.world / f"by {SECRET}.txt").write_bytes(SECRET.encode())
        self.assertEqual(search(), ["a file name holds private text 1", "a file with such a name holds private text 1"])
        (self.world / f"by {SECRET}.txt").unlink()
        self.assertEqual(search([f"--user={SECRET}"], WHO=SECRET), ["the command holds private text 1", "the variable WHO holds private text 1"])
        self.assertEqual(search(given={"the record": json.dumps({"named": {"X": "Zo\u00eb"}})}), ["the record holds private text 3"])
        (self.world / "session" / "journal").write_bytes(b"x")
        with mock.patch.object(Path, "read_bytes", side_effect=PermissionError):
            self.assertIn("session/journal cannot be read", search())
        with mock.patch.object(Path, "read_bytes", side_effect=FileNotFoundError):  # it went between the list and the look
            self.assertEqual(search(), [])

    def test_r4_06_each_look_reads_what_is_new_since_the_last_one(self):
        layout, program = self.world / "session" / "layout", self.folder / "program"
        program.mkdir()
        layout.parent.mkdir(parents=True)
        for number in range(5):
            (layout.parent / f"{number}").write_bytes(b"plain")
        look = surroundings.Search([SECRET], program, {}).at(self.world, [], {}, {})
        real, read = Path.read_bytes, []
        with mock.patch.object(Path, "read_bytes", lambda path: read.append(path.name) or real(path)):
            self.assertEqual((look(), sorted(read)), ([], ["0", "1", "2", "3", "4"]))
            layout.write_bytes(b"x" * len(SECRET))
            self.assertEqual((look(), read[5:]), ([], ["layout"]))
            self.assertEqual((look(), read[6:]), ([], []))
            layout.write_bytes(SECRET.encode())  # of the same size, and with another time
            os.utime(layout, (5, 5))
            self.assertEqual(look(), ["session/layout holds private text 1"])
            self.assertEqual(look(), ["session/layout holds private text 1"])

    def test_a_file_with_a_very_long_path_is_looked_at_too(self):
        entry, name = self.folder / "world-entry-1", self.deep(self.world)
        file = surroundings.far(entry / name)
        file.parent.mkdir(parents=True)
        file.write_text(f"of {SECRET}", encoding="utf-8")
        self.assertGreater(len(str(entry / name)), 260)
        self.assertEqual(surroundings.Search([SECRET], entry, {}).first, [f"{name} holds private text 1"])

    def test_a_private_text_too_short_to_look_for_is_refused(self):
        listed = self.folder / "private.txt"
        listed.write_text("\nab\n", encoding="utf-8")
        with self.assertRaisesRegex(Stop, r"private text \d+ is too short"):
            surroundings.private(listed, self.MACHINE)

    def test_a_short_name_of_the_machine_and_a_list_from_any_editor(self):
        listed = self.folder / "private.txt"
        listed.write_text("first one\nsecond\n", encoding="utf-8-sig")
        found = surroundings.private(listed, {"USERNAME": "Li", "USERPROFILE": "C:\\Users\\Li"})
        self.assertEqual([text for text in found if text in ("Li", "C:\\Users\\Li", "first one", "second")], ["C:\\Users\\Li", "first one", "second"])


class Windows(Case):
    """window.py on the calls of a Windows that is not there."""

    def setUp(self):
        super().setUp()
        self.api, self.ready = fakes.Windows(), self.folder / "ready.json"
        self.ready.write_text(json.dumps(fakes.READY), encoding="utf-8")
        self.count = self.folder / "previews"
        self.count.write_bytes(b"")
        self.api.pixels = [self.drawn(1)]
        self.window = window.Window(lambda: (["game.exe"], {"A": "b"}, self.folder, self.ready), self.api, self.clock)

    @staticmethod
    def drawn(blue):
        """The pixels of a window whose first one says which look it is."""
        return bytes([blue]) + bytes(4 * 1280 * 720 - 1)

    def do(self, action, seconds=10**6):
        return self.window.do(action, self.clock.now + seconds)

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

    def test_a_keyboard_is_a_us_one_by_its_keys_and_not_by_its_language(self):
        codes = {window.SCAN[name]: sign for name, sign in window.SIGNS.items()}
        self.assertEqual(len(codes), 47)

        class Machine:
            GetWindowThreadProcessId = staticmethod(lambda handle, out: 1)

            def __init__(self, layout, swapped=False, **other):
                self.signs = codes | {window.SCAN[name]: sign for name, sign in other.items()}
                self.GetKeyboardLayout, self.GetSystemMetrics = lambda thread: layout, lambda which: int(swapped)
                self.MapVirtualKeyExW = lambda key, kind, held: (key if kind == 3 else ord(self.signs[key])) if held == layout else 0
        for machine, wanted in ((Machine(0x04090409), window.US), (Machine(0x08040804), window.US), (Machine(0x08040804, True), 0),
                                (Machine(0x04070407, Y="Z", Z="Y"), 0x0407), (Machine(0x08090809, Apostrophe="#"), 0x0809),
                                (Machine(0x04090409, A="Q"), 0)):
            self.assertEqual(window.Api.keyboard(machine, 7), wanted)

    def test_the_window_comes_to_the_front_when_windows_refuses_it(self) -> None:
        """Without a right to the front the title bar is clicked, and only where the program's own window lies."""
        class Desk:
            gives, over = False, False

            def __init__(self) -> None:
                self.top, self.sent, self.laid = 1, [], []

            def SetForegroundWindow(self, one: int) -> None:
                self.top = one if self.gives else self.top

            def SetWindowPos(self, one: int, place: int, *rest: int) -> None:
                self.laid.append((one, place, rest[-1]))

            def front(self) -> int:
                return self.top

            def pointer(self) -> tuple[int, int]:
                return 5, 6

            def size(self, one: int) -> tuple[int, int]:
                return 1280, 720

            def on_screen(self, one: int, x: int, y: int) -> tuple[int, int]:
                return 100 + x, 50 + y

            def under(self, x: int, y: int) -> int:
                return 1 if self.over else 7

            def send(self, event: tuple) -> bool:
                self.sent.append(event)
                return True
        given, refused, covered = Desk(), Desk(), Desk()
        given.gives, covered.over = True, True
        with mock.patch.object(window.time, "time", return_value=9.5):
            did = [window.Api.bring_to_front(desk, 7) for desk in (given, refused, covered)]
        self.assertEqual(did, [[], [["move", 740, 38, 9.5], ["button", "left", True, 9.5], ["button", "left", False, 9.5], ["move", 5, 6, 9.5]], []])
        self.assertEqual((given.top, given.laid, given.sent), (7, [], []))
        self.assertEqual(refused.laid, [(7, -1, 0x13), (7, -2, 0x13)])
        self.assertEqual(refused.sent, [("move", 740, 38), ("button", "left", True), ("button", "left", False), ("move", 5, 6)])
        self.assertEqual(covered.sent, [])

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
        self.assertEqual(self.api.log, [("empty clipboard", False), ("start", ["game.exe"], {"A": "b"}, self.folder)])
        self.assertEqual(self.api.focus, self.api.OURS)

    def test_what_keeps_a_window_from_opening(self):
        cases = ((dict(language=0x0407), {}, "wrong keyboard"), (dict(found=[]), {}, "no answer"), (dict(found=[11, 22]), {}, "no answer"),
                 ({}, {"bring to front 1": True}, "lost focus"), ({}, {f"empty clipboard {n}": True for n in range(1, 199)}, "private text"))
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

    def test_a_picture_is_the_window_at_rest(self):
        self.opened()
        self.api.pixels = [self.drawn(2), self.drawn(3), self.drawn(3)]
        self.assertEqual(self.window.see(), (window.png(self.drawn(3), *driver.SIZE), {"answer": None, "row": [], "previews": 0, "capture": self.window.capture}))  # nothing to compare with
        self.do(press("U"))
        self.clock.sleep(1)
        self.assertEqual(self.window.see(), (window.png(self.drawn(3), *driver.SIZE), {"answer": None, "row": [], "previews": 0, "capture": self.window.capture}))  # nothing changed
        self.api.pixels = [self.drawn(n % 200 + 1) for n in range(1000)]  # it never rests
        before = self.clock.now
        self.window.see()
        self.assertLess(self.clock.now - before, window.REST + 2 * window.NEXT)

    def test_the_previews_are_counted_and_not_read(self):
        self.opened()
        self.assertEqual(self.window.previews(), 0)
        self.count.write_bytes(b"\xff\n{}\nhalf a li")
        self.assertEqual((self.window.previews(), self.window.see()[1]["previews"]), (2, 2))
        self.count.unlink()
        for step in (self.window.previews, self.window.see):
            with self.assertRaisesRegex(Stop, "incomplete evidence"):
                step()

    def test_a_picture_counts_only_the_previews_that_it_had_the_time_to_show(self):
        self.opened()
        self.window.see()
        looks = iter(range(100))

        def draw(*_):  # the preview is counted at the third look and drawn two looks later
            look = next(looks)
            if look == 2:
                self.count.write_bytes(b"\n")
            return self.drawn(1 if look < 4 else 2)
        self.api.draw = draw
        picture, moved = self.window.see()
        self.assertEqual((zlib.decompressobj().decompress(picture[picture.index(b"IDAT") + 4:], 4)[3], moved["previews"]), (2, 1))
        lines = itertools.count(1)
        self.api.draw = lambda *_: (self.count.write_bytes(b"\n" * next(lines)), self.drawn(1))[1]  # it never rests
        self.assertEqual(self.window.see()[1]["previews"], len(self.count.read_bytes()) - 2)  # the last picture is not trusted to show the last

    def test_k2_r1_02_the_last_look_at_the_count_is_right_before_the_first_event(self):
        """Wherever a preview comes up in the preparation of an action, no event goes out; of an action that is under way all do."""
        drag = {"do": "drag", "x": 0, "y": 9, "to_x": 9, "to_y": 0}
        for action in (press("Enter"), press("Z", "Ctrl"), click(3, 4), drag, {"do": "type", "text": "ab"}, {"do": "scroll", "x": 1, "y": 2, "by": 3}):
            for call in ("empty_clipboard_1", "front_1", *(("on_screen_1", "size_1", "under_1") if "x" in action else ())):
                with self.subTest(action, call=call):
                    self.setUp()
                    self.opened(**{call: lambda: self.count.write_bytes(b"1\n") and None})
                    self.assertEqual((self.do(action), self.window.went()), (NOTHING, []))
                    self.assertEqual((self.do(action), self.window.went()), (NOTHING, []))  # and nothing until somebody has looked
                    self.assertEqual(self.window.see()[1]["previews"], 1)
                    self.assertEqual((self.do(action), len(self.window.went())), (DONE, len(window.events(action))))
            self.setUp()
            self.opened(send_1=lambda: self.count.write_bytes(b"1\n") and None)
            self.assertEqual((self.do(action), len(self.window.went())), (DONE, len(window.events(action))))

    def test_a_picture_says_when_its_last_look_was_taken(self):
        self.opened()
        draw, drawn = self.api.draw, []

        def timed(*given):
            drawn.append(self.clock.perf_counter_ns())
            return draw(*given)
        self.api.draw = timed
        self.api.pixels = [self.drawn(2), self.drawn(3), self.drawn(3), self.drawn(3)]
        before, after = self.window.see()[1]["capture"]
        self.assertGreater(len(drawn), 2)
        self.assertTrue(drawn[-2] < before < drawn[-1] < after, "it is not the last look")

    def test_what_moves_after_an_input_stands_in_a_row_under_the_picture(self):
        def row(*looks):
            """The blue of the first pixel of the picture and of each small one, and what is said of them."""
            self.setUp()
            self.opened()
            self.window.see()
            self.do(press("U"))
            self.api.pixels = [self.drawn(look) for look in looks]
            made, moved = self.window.see()
            width, height = struct.unpack_from(">II", made, 16)
            lines = zlib.decompress(made[made.index(b"IDAT") + 4:-16])
            self.assertEqual(len(lines), height * (1 + 3 * width))
            places = [(0, 0)] + [(at * 320, 720) for at in range(4) if height == 900]
            self.assertEqual(spend.png_size(paid.blocks([made])[0]["source"]["data"]), driver.SIZE if height == 720 else driver.ROWED)
            return [lines[y * (1 + 3 * width) + 3 + 3 * x] for x, y in places], moved
        blue, moved = row(7)  # it looks different at once, and rests
        self.assertEqual((blue, moved["row"]), ([7], []))
        self.assertAlmostEqual(moved["answer"], window.GAP, places=3)
        blue, moved = row(1, 1, 2, 3, 9)
        self.assertEqual(blue, [9, 2, 3, 0, 0])
        self.assertEqual((moved["answer"], len(moved["row"])), (moved["row"][0], 2))
        self.assertAlmostEqual(moved["answer"], window.GAP + 2 * window.NEXT, places=3)
        blue, moved = row(*range(2, 22), 99)  # four stand for more, the first and the last of them too
        self.assertEqual((blue[0], blue[1], blue[4], len(moved["row"])), (99, 2, 21, 4))
        self.assertEqual((sorted(blue[1:]), sorted(moved["row"])), (blue[1:], moved["row"]))
        blue, _ = row(2, 1)  # something flashed, and the window looks as before
        self.assertEqual(blue, [1, 2, 0, 0, 0])
        shot = b"".join(bytes([x // 4, y // 4, 0, 0]) for y in range(720) for x in [*range(1000), *range(280)])
        small = window.side_by_side([shot, shot])
        self.assertEqual(len(small), 4 * 1280 * 180)
        self.assertEqual([small[4 * (1280 * 7 + x):][:2] for x in (5, 325, 645)], [bytes([5, 7]), bytes([5, 7]), bytes(2)])

    def test_without_the_windows_own_picture_there_is_none(self):
        for state, faults, error in ((dict(pixels=[None]), {}, "no answer"), (dict(pixels=[bytes(4 * 1280 * 720)]), {}, "empty"),
                                     (dict(answers=lambda *at: False), {}, "does not answer"), ({}, {"size_1": (1280, 700)}, "wrong size"),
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

    def test_a_window_that_opens_a_long_solve_is_waited_for(self):
        """It answers nobody until the solve is there, and changes then. One that never answers again is a fault, after the time of an opening."""
        self.opened()
        self.window.see()
        self.do(click(3, 4))
        there, sent = self.clock.monotonic() + 40, self.window.touched
        for looks in ([self.drawn(1), self.drawn(1), self.drawn(2)], [self.drawn(3)]):  # the solve is drawn a little later, or at once
            self.api.pixels = looks
            self.api.answers = lambda *at: self.clock.monotonic() >= there
            _, moved = self.window.see()
            self.assertTrue(there - sent <= moved["answer"] < there - sent + 1, moved)
            self.do(click(3, 4))
            there, sent = self.clock.monotonic() + 40, self.window.touched
        began = self.clock.monotonic()
        self.api.answers = lambda *at: False
        with self.assertRaisesRegex(Stop, "does not answer"):
            self.window.see()
        self.assertGreaterEqual(self.clock.monotonic(), began + window.OPEN)
        ends = self.clock.monotonic() + 9

        def ended(*at):  # nobody answers, and then the program is gone
            self.api.exit = 0 if self.clock.monotonic() >= ends else None
            return False
        self.api.answers = ended
        self.assertRaises(Exited, self.window.see)
        self.assertLess(self.clock.monotonic(), ends + 1)

    def test_an_action_is_sent_to_the_window_alone(self):
        self.opened()
        self.assertEqual(self.do(click(3, 4)), DONE)
        self.assertEqual(self.api.log, [("empty clipboard", True), ("move", 103, 54), ("button", "left", True), ("button", "left", False)])
        other = fakes.Windows.OTHER
        cases = (({"under_1": other}, NOTHING, 0), ({"under_2": other}, PART, 1), ({"send_1": True}, NOTHING, 0), ({"send_2": True}, PART, 1),
                 ({"pointer_1": (900, 900)}, PART, 1), ({"front_1": other}, "lost focus", 0), ({"front_3": other}, "lost focus", 2),
                 # R4-14: the pointer is somewhere else in the window, the window has another size, or something lies over it
                 ({"pointer_2": (104, 54)}, PART, 1), ({"pointer_3": (104, 54)}, PART, 2), ({"size_1": (1280, 719)}, NOTHING, 0),
                 ({"size_2": (1280, 719)}, PART, 1), ({"size_3": (1281, 720)}, PART, 2), ({"under_3": other}, PART, 2))
        drag = {"do": "drag", "x": 0, "y": 100, "to_x": 100, "to_y": 0}
        for action, (faults, outcome, sent) in [*((click(3, 4), case) for case in cases), (drag, ({"under_13": other}, PART, 12)),
                                                (drag, ({"pointer_13": (1, 1)}, PART, 12)), ({"do": "scroll", "x": 1, "y": 1, "by": 3}, (
                                                    {"pointer_3": (1, 1)}, PART, 2))]:
            with self.subTest(faults, action=action):
                self.setUp()
                self.opened(**faults)
                if outcome == "lost focus":
                    self.assertRaisesRegex(Stop, outcome, self.do, action)
                else:
                    self.assertEqual(self.do(action), outcome)
                self.assertEqual(len(self.api.log) - 1, sent)
                self.assertEqual((self.window.neutral(), self.api.down), ([], set()))

    def test_r4_13_what_went_in_is_answered_event_by_event(self):
        """The input breaks off at each event: Windows does not take it, or nobody knows whether it did."""
        for action in (press("Z", "Ctrl", "Shift"), click(3, 4), {"do": "drag", "x": 0, "y": 9, "to_x": 9, "to_y": 0}, {"do": "hold", "key": "A"},
                       {"do": "type", "text": "ab"}, {"do": "scroll", "x": 1, "y": 2, "by": 3}):
            planned = [("move", event[1] + 100, event[2] + 50) if event[0] == "move" else event for event in window.events(action)]
            for number, known in itertools.product(range(1, len(planned) + 1), (True, False)):
                with self.subTest(action, number=number, known=known):
                    self.setUp()
                    self.opened(**{f"send_{number}": True if known else OSError("x")})
                    if known:
                        self.assertEqual(self.do(action), PART if number > 1 else NOTHING)
                    else:
                        self.assertRaises(OSError, self.do, action)
                    went = self.window.went()
                    self.assertEqual([tuple(event[:-1]) for event in went], planned[:number - known])
                    self.assertEqual([event[-1] is None for event in went], [False] * (number - 1) + [True] * (not known))
                    self.assertEqual(self.window.went(), [])
                    # R4-12: every key that is down, or may be, is let go, and the events of that are answered too.
                    held = {event[1] for event in went if event[0] in ("key", "button") and event[2]} - {
                        event[1] for event in went if event[0] in ("key", "button") and not event[2] and event[-1]}
                    self.assertEqual((self.window.neutral(), self.api.down), ([], set()))
                    let_go = self.window.went()
                    self.assertEqual({event[1] for event in let_go}, held)
                    self.assertTrue(all(event[0] in ("key", "button") and not event[2] and event[3] for event in let_go))

    def test_r4_12_what_a_killed_driver_held_is_let_go(self):
        self.api.down = {"A", "Ctrl", "left", "F12"}
        self.assertEqual(self.window.neutral(), [])
        self.assertEqual((self.api.down, {tuple(event[:3]) for event in self.window.went()}),
                         (set(), {("key", "A", False), ("key", "Ctrl", False), ("button", "left", False), ("key", "F12", False)}))

    def test_r4_08_no_event_goes_in_after_the_deadline(self):
        for action in ({"do": "type", "text": "x" * 1000}, {"do": "drag", "x": 0, "y": 9, "to_x": 9, "to_y": 0}):
            for seconds in (0.0, 0.01, 0.05, 0.1):
                self.setUp()
                self.opened()
                began = self.clock.now
                self.assertEqual(self.do(action, seconds), PART if seconds else NOTHING)
                times = [event[-1] for event in self.window.went()]
                self.assertEqual(bool(times), bool(seconds))
                self.assertTrue(all(at <= round(1_800_000_000 + began + seconds, 3) for at in times))
        self.setUp()  # what comes before the first event counts too
        self.opened(empty_clipboard_1=lambda: self.clock.sleep(5))
        self.assertEqual((self.do(press("U"), 5), self.window.went()), (NOTHING, []))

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
            self.assertEqual(self.do(CLOSE), PART)
            self.window.neutral()
            self.assertEqual(self.api.down, set())
        self.setUp()
        self.opened()
        self.api.exit = 0
        self.assertRaises(Exited, self.do, press("U"))
        self.assertEqual(self.api.log, [])

    def test_a_key_that_stays_down_is_named(self):
        self.opened(is_down_Shift_2=True)
        self.do({"do": "hold", "key": "Shift"})
        self.assertEqual(self.window.neutral(), ["Shift"])
        self.assertEqual(self.window.neutral(), [])

    def test_the_clipboard_holds_nothing_of_another_program(self):
        self.opened(**{f"empty clipboard {n}".replace(" ", "_"): True for n in range(1, 199)})
        self.assertRaisesRegex(Stop, "private text in reach", self.do, press("V", "Ctrl"))
        self.assertEqual(self.api.down, set())

    def copy(self, ready=True, counts=True):
        """The window of a practice copy comes up in front, with a folder of its own in the run's."""
        folder = self.folder / "practice-1"
        folder.mkdir()
        if counts:
            (folder / "previews").write_bytes(b"")
        if ready:
            (folder / "ready.json").write_text("{}", encoding="utf-8")
        self.api.found, self.api.focus = [self.api.OURS, self.api.COPY], self.api.COPY
        return folder

    def test_a_practice_copy_is_seen_and_played_in_its_own_window(self):
        self.opened()
        self.window.see()
        self.copy()
        self.assertEqual((self.do(press("U")), self.window.went()), (NOTHING, []))  # nobody has shown it to the solver yet
        self.assertEqual((self.window.see()[1].get("copy"), self.api.drawn), (True, self.api.COPY))
        self.assertEqual((self.do(click(3, 4)), len(self.window.went())), (DONE, 3))
        self.api.focus = self.api.OURS  # back in the solve's window, which nobody has looked at since
        self.assertEqual((self.do(press("U")), self.window.went()), (NOTHING, []))
        self.assertEqual((self.window.see()[1].get("copy"), self.api.drawn), (None, self.api.OURS))
        self.assertEqual(self.do(press("U")), DONE)

    def test_the_drivers_own_click_for_the_front_is_in_the_record(self):
        """It moves the pointer and presses a button beside the solver's actions, so the next look says when, and it counts for none of them."""
        first, second = [["move", 740, 38, 1.0], ["button", "left", True, 1.1]], [["button", "left", False, 2.0]]
        self.api.clicks = [first, second]
        self.window.open()
        self.assertEqual((self.window.went(), self.window.see()[1].get("front"), "front" in self.window.see()[1]), ([], first, False))
        self.copy()
        self.window.see()
        self.api.found, self.api.focus = [self.api.OURS], self.api.OTHER
        self.assertEqual((self.window.see()[1].get("front"), self.window.went()), (second, []))
        self.assertNotIn("front", self.window.see()[1])

    def test_a_list_that_brings_the_copy_up_breaks_off(self):
        """Not one event of an action goes to a window that came up in the middle of it."""
        self.opened(send_3=lambda: self.copy() and None)
        self.window.see()
        self.assertEqual(self.do({"do": "type", "text": "abc"}), PART)
        self.assertEqual(len(self.window.went()), 3)

    def test_the_solve_comes_back_when_the_copy_has_closed(self):
        self.opened()
        self.copy()
        self.window.see()
        self.api.found, self.api.focus = [self.api.OURS], self.api.OTHER  # Windows gives the front to whoever is next
        self.window.see()
        self.assertEqual((self.api.drawn, self.api.focus, self.do(press("U"))), (self.api.OURS, self.api.OURS, DONE))
        self.api.focus = self.api.OTHER  # but another program in front stays what it is
        self.window.see()
        self.assertRaisesRegex(Stop, "lost focus", self.do, press("U"))

    def test_a_copy_that_is_closing_is_no_fault(self):
        """It answers no more, draws nothing or has lost its size while it still stands; then it is gone. One that stays so is a fault."""
        unwilling = {"answers": lambda *at: False, "draw": lambda *at: None, "size": lambda *at: (0, 0)}
        for name, broken in unwilling.items():
            for stays in (False, True):
                with self.subTest(name, stays=stays):
                    self.setUp()
                    self.opened()
                    self.copy()
                    self.window.see()
                    began, real, sleep = self.clock.now, getattr(self.api, name), self.clock.sleep
                    setattr(self.api, name, lambda handle, *at, real=real, broken=broken: broken() if handle == self.api.COPY else real(handle, *at))

                    def gone(seconds):
                        sleep(seconds)
                        if self.clock.now > began + 4 and not stays:
                            self.api.found, self.api.focus = [self.api.OURS], self.api.OTHER
                    self.clock.sleep = gone
                    if stays:
                        self.assertRaisesRegex(Stop, "no answer from the program|wrong size", self.window.see)
                    else:
                        self.assertEqual((self.window.see()[1].get("copy"), self.api.drawn, self.api.focus), (None, self.api.OURS, self.api.OURS))
                        self.assertLess(self.clock.now, began + 20)

    def test_the_copys_previews_count_too(self):
        self.opened()
        self.count.write_bytes(b"1\n")
        folder = self.copy()
        self.assertEqual(self.window.see()[1]["previews"], 1)
        (folder / "previews").write_bytes(b"1\n2\n")
        self.assertEqual(self.window.previews(), 3)

    def test_a_copy_that_does_not_get_ready_or_does_not_count_is_not_played(self):
        for given, reason in ((dict(ready=False), "no answer from the program"), (dict(counts=False), "incomplete evidence")):
            with self.subTest(reason):
                self.setUp()
                self.opened()
                self.copy(**given)
                self.assertRaisesRegex(Stop, reason, self.window.see)
        self.setUp()
        self.opened()
        folder, began = self.copy(ready=False), self.clock.now

        def sleep(seconds, real=self.clock.sleep):  # it gets ready after some seconds, and nobody sees it half made
            real(seconds)
            if self.clock.now > began + 6:
                (folder / "ready.json").write_text("{}", encoding="utf-8")
        self.clock.sleep = sleep
        self.assertEqual((self.window.see()[1].get("copy"), self.clock.now > began + 6), (True, True))

    def test_a_program_that_closes_takes_its_copy_with_it(self):
        self.opened()
        self.copy()
        self.window.see()
        asked, self.api.ask_to_close = [], lambda handle: (asked.append(handle), vars(self.api).update(found=[], exit=0))
        self.assertEqual((self.window.close(), asked), ({"code": 0, "ended": False}, [self.api.OURS]))
        self.setUp()
        self.opened()
        self.copy()
        self.api.ask_to_close = lambda handle: vars(self.api).update(exit=0)  # the copy stays: it had to be ended
        self.assertEqual(self.window.close(), {"code": 0, "ended": True})

    def test_what_a_start_shows_of_itself(self):
        self.opened()
        self.assertEqual(self.window.facts(), {"card": None, "screen": fakes.SCREEN})
        (self.folder / "godot.log").write_text(fakes.LOG.format("NVIDIA GeForce RTX 4080 SUPER"), encoding="utf-8")
        self.assertEqual(self.window.facts()["card"], "NVIDIA GeForce RTX 4080 SUPER")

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
        self.assertEqual((api.windows(), api.job.processes()), ([], []))
        self.assertFalse(api.exists(0))
        self.assertEqual({name: type(value) for name, value in api.screen().items()}, {"card": str} | dict.fromkeys(fakes.SCREEN, int))
        self.assertGreater(api.GetSystemMetrics(78), 0)

    @unittest.skipUnless(sys.platform == "win32", "the calls of Windows")
    def test_a_program_ends_with_its_job_and_all_that_it_started(self):
        """With a Python that has no window and starts another one."""
        quiet, api = Path(sys.base_prefix) / "pythonw.exe", window.Api()
        inner = Subscription.INNER.replace("sys.argv[1]", "'inner'")  # it ends with its file
        for end in (api.end_job, lambda: api.job.system.CloseHandle(api.job.handle)):  # the driver ends it, or dies
            process = api.start([str(quiet), "-c", f"import subprocess, sys; subprocess.run([sys.executable, '-c', {inner!r}])"],
                                dict(os.environ), self.folder)
            until = time.monotonic() + 300
            while not (self.folder / "inner").exists() or not (pid := (self.folder / "inner").read_text()):
                self.assertLess(time.monotonic(), until)
                time.sleep(0.05)
            self.assertEqual((process.poll(), api.windows()), (None, []))
            self.assertLessEqual({process.pid, int(pid)}, set(api.job.processes()))  # a practice copy is such a second one
            end()
            self.assertIsNotNone(process.wait(300))
            self.assertTrue(Subscription.gone(self, pid), "what the program started is still there")
            (self.folder / "inner").unlink()
            api.job.handle = None


class Paid(Case):
    """The paid channel up to the bytes of its requests, on a temporary ledger."""

    def setUp(self):
        Case.setUp(self)
        spend.Ledger().create()

    def played(self, unit, turns, faults=None, **more):
        self.line = fakes.Connection(turns, faults, **more)
        return paid.play(unit, paid.channel(unit, "the-key", self.line))

    def test_a_whole_unit(self):
        result = self.played(self.unit("M6"), [[act(press("U"))], [], [act()], "cut", [finish()]])
        self.ends(result, "finish", "finished")
        bodies, asked = self.line.bodies[:5], self.line.bodies[5:]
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
        # The questions follow in the same conversation: two moments with their pictures, the whole, and the form of the report.
        said = [body["messages"][-1]["content"] for body in asked]
        self.assertEqual([[block["type"] for block in one] for one in said], [["tool_result", "image", "text"], ["image", "text"], ["text"], ["text"]])
        self.assertEqual([row["moment"] for row in self.rows("answer")], ["the first turn", "the first surprise", "the task", "the end"])
        self.assertEqual(asked[0]["messages"][:len(bodies[4]["messages"])], bodies[4]["messages"])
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
                self.assertEqual((status["open"], status["units"]["run1/M6/1"]["requests"]), (["r2"], 3 + 3))  # with two questions and the form
                self.assertEqual((unit.used["decisions"], self.clock.now), (2, 33))  # 30 seconds after it, and three pictures
        self.setUp()
        self.ends(self.played(self.unit("M6"), [[finish()]], {f"messages {n}": 529 for n in range(1, 5)}), "no reply")
        self.assertEqual((len(self.line.bodies), self.clock.now), (4, 181))  # after 30, 60 and 90 seconds

    def test_r5_1_no_failure_is_told_in_its_own_words(self):
        """What an exception of the connection says itself, or a server's answer, may hold the request's headers, and so the key."""
        def answer(kind):
            return json.dumps({"type": "error", "error": {"type": kind, "message": f"the key {FAKE}"}}).encode()
        for place in ("connect 1", "messages 1", "answer 1", "read 1"):
            for error, reason, words in ((ValueError(f"Invalid header value {FAKE!r}"), "budget refused", "ValueError"),
                                         (UnicodeEncodeError("latin-1", FAKE, 0, 1, FAKE), "budget refused", "UnicodeEncodeError"),
                                         (RuntimeError(FAKE), "budget refused", "RuntimeError"), (OSError(5, FAKE, FAKE), "finish", "OSError"),
                                         (http.client.BadStatusLine(FAKE), "finish", "BadStatusLine")):
                with self.subTest(place, error=type(error).__name__):
                    self.told_without_key({place: error}, reason, words)
        for given, reason, words in (((401, answer("authentication_error")), "budget refused", "HTTP 401, authentication_error"),
                                     ((400, answer(FAKE)), "budget refused", "HTTP 400, another error"),
                                     ((403, FAKE.encode()), "budget refused", "HTTP 403, another error"),
                                     ((529, answer("overloaded_error")), "finish", "HTTP 529, overloaded_error"),
                                     ((200, b"{" + FAKE.encode()), "budget refused", "JSONDecodeError")):
            with self.subTest(given[0]):
                self.told_without_key({"messages 1": given}, reason, words)

    def told_without_key(self, faults, reason, words):
        self.setUp()
        result = self.played(self.unit("M6"), [[finish()], [finish()]], faults)
        self.assertEqual(result["reason"], reason)
        self.assertIn(words, [row["why"].split(": ")[-1] for row in self.rows("no reply", "no request")])
        self.assertIn("r1", spend.Ledger().status()["open"])  # nobody knows what had left
        self.hidden(json.dumps(result))

    def test_r5_1_a_foreign_exception_is_named_and_never_quoted(self):
        """`fault` tells the name of an exception and where it came through, and nothing that it says itself, nor what it came from."""
        def fails(error, cause=None):
            try:
                raise error from cause
            except type(error) as caught:
                return driver.fault(caught)
        for error in (RuntimeError(FAKE), OSError(5, FAKE, FAKE), KeyError(FAKE), json.JSONDecodeError(FAKE, FAKE, 0), type("Odd", (Exception,), {"__str__": lambda _: FAKE})()):
            said = fails(error, ValueError(FAKE))
            self.assertRegex(said, rf"^{type(error).__name__} < test_k2_driver\.py:\d+$")
        self.assertEqual(fails(Stop("fixture", "our own words")), "fixture: our own words")
        self.assertEqual(fails(record.Damaged("our own words")), "our own words")
        for step in ("open 1", "see 1", "do 1", "neutral 2", "close 1"):  # and wherever a unit meets one
            with self.subTest(step):
                self.setUp()
                result = Case.play(self, self.unit("M6", faults={step: RuntimeError(FAKE)}), act(press("U")), finish())
                self.assertRegex(json.dumps(result), "RuntimeError < ")
                self.hidden(json.dumps(result))

    def test_r5_1_one_function_words_every_failure(self):
        """In what a paid unit runs through, a caught exception is only handed on, looked into for its own fields, or given to `why` or
        `fault`. Nobody puts it into a text. play.py's `refused` is looked through by the same rule: its parameter is such an exception."""
        for name in ("paid.py", "driver.py", "play.py", "spend.py"):
            tree = ast.parse((FOLDER / name).read_text(encoding="utf-8"))
            if name == "spend.py":  # its other functions never see the transport
                tree = next(one for one in tree.body if isinstance(one, ast.FunctionDef) and one.name == "send")
            hands = [one for one in ast.walk(tree) if isinstance(one, ast.ExceptHandler) and one.name]
            hands += [SimpleNamespace(name="error", body=one.body) for one in ast.walk(tree) if isinstance(one, ast.FunctionDef) and one.name == "refused"]
            for handler in hands:
                for node in (node for line in handler.body for node in ast.walk(line)):
                    used = [node.value] if isinstance(node, ast.FormattedValue) else node.args if isinstance(node, ast.Call) \
                        and getattr(node.func, "id", getattr(node.func, "attr", "")) not in ("why", "fault", "refused", "isinstance", "append", "getattr", "come_back") else []
                    for one in used:
                        self.assertFalse(isinstance(one, ast.Name) and one.id == handler.name, f"{name}, line {one.lineno}")

    def test_r5_1_only_what_never_left_gives_its_reservation_back(self):
        """The limits are looked at once before the connection is opened: what stays here then has cost nothing for certain."""
        reserve = spend.Ledger._reserve
        delay = iter([61])

        def slowly(*given):
            self.clock.sleep(next(delay, 0))
            return reserve(*given)
        with mock.patch.object(spend.Ledger, "_reserve", slowly):
            result = self.played(self.unit("M6", limits={"minutes": 3}), [[finish()]])
        self.ends(result, "finish", "finished")
        status = spend.Ledger().status()
        self.assertEqual((status["open"], status["reserved"], len(self.rows("asked"))), ([], 0, 4))  # the first, the second, a question and the form
        self.assertEqual([(row["why"], row["open"]) for row in self.rows("no reply")], [("not sent: the limits have changed", None)])
        self.assertEqual(len(self.line.bodies), 3)
        self.assertIn('"kind":"unsent","id":"r1"', spend.LEDGER.read_text())

    def test_r3_13_every_request_ends_with_the_limits_of_its_moment(self):
        self.played(self.unit("M6"), [[act(press("U"))], [finish()]], {"messages 1": 529, "messages 2": 529})
        said = [" ".join(block["text"] for block in body["messages"][-1]["content"] if block["type"] == "text") for body in self.line.bodies]
        self.assertEqual([text.rsplit(", ", 1)[1] for text in said[:3]], ["34 minutes.", "34 minutes.", "33 minutes."])

    def test_r4_08_no_request_leaves_after_its_moment(self):
        """Whatever takes too long before the first byte: the evidence, the reservation, the connection. Then nothing is sent."""
        def slow(seconds):
            return lambda *_, **__: self.clock.sleep(seconds)
        reserve, connect = spend.Ledger._reserve, fakes.Connection.connect
        for seconds, reason in ((100, "minutes used up"), (61, "finish")):  # past the end, and only past the minute that the request names
            for place in ("reservation", "connection", "evidence"):
                with self.subTest(place, seconds=seconds):
                    self.setUp()
                    unit, delay = self.unit("M6", limits={"minutes": 1 if reason != "finish" else 3}), iter([slow(seconds)])
                    put = unit.evidence.put

                    def late(real, *given, **fields):
                        next(delay, slow(0))()
                        return real(*given, **fields)
                    if place == "evidence":
                        unit.evidence.put = lambda kind, **fields: late(put, kind, **fields) if kind == "sent" else put(kind, **fields)
                    with mock.patch.object(spend.Ledger, "_reserve", lambda *given: (late if place == "reservation" else lambda real, *more: real(*more))(
                            reserve, *given)), mock.patch.object(fakes.Connection, "connect", lambda line: late(connect, line) if place == "connection" else None):
                        result = self.played(unit, [[finish()]])
                    self.assertEqual(result["reason"], reason, result)
                    played = [body for body in self.line.bodies if not re.search("What did you expect|JSON object", json.dumps(body["messages"][-1]))]
                    self.assertEqual(len(played), reason == "finish")
                    if played:  # its last words are the limits of its own moment
                        self.assertIn("1 minutes.", json.dumps(played[0]["messages"][-1]))
                    # Only what stayed here before the connection was opened gives its reservation back.
                    self.assertEqual("r1" in spend.Ledger().status()["open"], place != "reservation")
        self.setUp()  # the time that is left goes down to the connection itself, and nothing is added to it
        self.played(self.unit("M6", limits={"minutes": 1}), [[act({"do": "wait", "ms": 50_000})], [finish()]])
        self.assertEqual([round(seconds) for seconds, _ in itertools.groupby(self.line.waits)], [60, 9, 300])  # and the question has its own

    def test_a_request_does_not_set_out_right_before_a_minute_ends(self):
        """It would stay here when the minute changes, and its reservation would weigh to the unit's end."""
        reserve = spend.Ledger._reserve

        def slowly(*given):
            self.clock.sleep(2)
            return reserve(*given)
        for waited in (55, 55.5, 56, 56.9):  # the first request took two seconds, and the picture after the wait one
            with self.subTest(waited), mock.patch.object(spend.Ledger, "_reserve", slowly):
                self.setUp()
                result = self.played(self.unit("M6"), [[act({"do": "wait", "ms": int(1000 * waited)})], [finish()]])
                self.ends(result, "finish", "finished")
                self.assertEqual(spend.Ledger().status()["open"], [])
                self.assertIn(" 33 minutes.", json.dumps(self.line.bodies[1]["messages"][-1])[-200:])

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
            left, self.asked = iter(replies), []

            def send(asked):
                self.asked.append(copy.deepcopy(asked))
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
        self.assertEqual((result["used"]["decisions"], len(self.asked[2]["messages"])), (3, 3))  # thrown away: only the limits are new
        self.assertNotIn("tool_use", json.dumps(self.asked[2]["messages"]))

    def test_only_the_first_call_of_a_reply_is_done(self):
        result = self.played(self.unit("M6"), [[act(press("U")), act(press("R"))], [finish()]])
        self.ends(result, "finish", "finished")
        self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"]), (["U"], 2, 1))
        self.assertEqual([block["is_error"] for block in self.line.bodies[1]["messages"][-1]["content"]], [False, True])

    def simulated(self, task, number=1, faults=None, entry=False, size=0, **more):
        """A unit, or its entry, of all its decisions with the real prompt, the largest pictures and the real sizes of what is said. Each
        reply of a decision has `size` bytes more of thought and its signature, which go back with every later request."""
        name, view = f"{task}-{number}-{entry}", check.solver_view(TASK[task])
        self.world, level = self.folder / f"world-{name}", cards.cards(view["level"])
        self.program = fakes.Program(self.world, self.clock)
        self.program.size = driver.ROWED
        unit = driver.Unit(f"run1/{task}/{number}", driver.ENTRY if entry else view, level, start(task), self.program,
                           record.Evidence(self.folder / f"evidence-{name}", self.world, self.folder / "units" / name), clock=self.clock)
        turns = [[act(click(100, 100), press("U"), {"do": "wait", "ms": 500})] for _ in range(unit.task["limits"]["decisions"] - 1)]
        if size:
            turns = [{"stop_reason": "tool_use", "content": [{"type": "thinking", "thinking": "", "signature": "s" * size}, {
                "type": "tool_use", "id": f"sized_{number}_{entry}_{at}", "name": "act", "input": given[1]}]} for at, (given,) in enumerate(turns)]
        result = self.played(unit, [*turns, [act()]], faults, output=spend.PLAN[task][3], **more)
        return result, spend.Ledger().status()["units"].get(unit.name, {}).get("settled")

    def test_k2_p4_07_which_planned_units_fit_under_their_caps(self):
        """Every decision and every question is used up. M3 has room for all that and its entry. M6 has it without an entry; with a
        whole one the full bound does not fit any more near the end, and the unit stops before that request (packet.md, section 10)."""
        for task, cap, entry, fits in (("M3", 8, True, True), ("M6", 4, False, True), ("M6", 4, True, False)):
            with self.subTest(task, entry=entry):
                self.setUp()
                if entry:
                    result, _ = self.simulated(task, entry=True)
                    self.assertEqual((result["reason"], len(self.line.bodies)), ("decisions used up", spend.ENTRY + spend.QUESTIONS))
                result, cost = self.simulated(task)
                decisions = TASK[task]["limits"]["decisions"]
                reserved = [json.loads(line)["nano"] / spend.USD for line in spend.LEDGER.read_text().splitlines() if '"reserve"' in line]
                self.assertLess(cost + max(reserved), cap + reserved[0] * (not fits))
                self.assertLess(cost, cap)
                if fits:
                    self.assertEqual((result["reason"], len(self.line.bodies)), ("decisions used up", decisions + spend.QUESTIONS + spend.REPORT))
                    prefix, _, *sizes = spend.PLAN[task]  # the plan's numbers are those of the conversation
                    planned = spend.planned(task) if entry else spend.estimate(prefix, decisions + spend.QUESTIONS + spend.REPORT, *sizes)["usd"]
                    self.assertAlmostEqual(cost / planned, 1, delta=0.06)
                else:
                    self.assertEqual((result["reason"], result["stops_run"]), ("unit cap reached", False))
                    self.assertGreater(result["used"]["decisions"], decisions * 3 // 4)

    def test_a_unit_of_m3_fits_with_replies_twice_the_size_of_the_measured_ones(self):
        """The measured unit (M3 on the subscription, 28 December 2026) had 37 replies with 1,481 bytes in the mean and 2,938 at most
        without the report's. A unit whose replies are all as large as that one, and as long as the plan says, still plays to its end."""
        for entry in (True, False):
            result, cost = self.simulated("M3", entry=entry, size=2_938)
            asked = (spend.ENTRY + spend.QUESTIONS) if entry else TASK["M3"]["limits"]["decisions"] + spend.QUESTIONS + spend.REPORT
            self.assertEqual((result["reason"], len(self.line.bodies)), ("decisions used up", asked))
        self.assertLess(cost, 8)

    def test_r4_01_a_unit_whose_full_bound_does_not_fit_sends_nothing(self):
        """The prompt alone has more bytes than the cap has room for, whatever a count of its tokens might say."""
        unit = self.unit("M6")
        unit.prompt += " " * 600_000
        self.ends(self.played(unit, [[finish()]]), "unit cap reached")
        self.assertEqual((self.line.bodies, spend.Ledger().status()["reserved"]), ([], 0))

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

    def test_k2_p4_07_each_formal_run_has_its_own_share(self):
        """Owner, 27 December 2026: USD 20 for the first run and all that is not the second, USD 80 for the second."""
        self.assertEqual((spend.RUN_CAPS, spend.OTHER_CAP, spend.CAP), ({"run2": 80 * spend.USD}, 20 * spend.USD, 100 * spend.USD))
        books = spend.Books()
        for unit, settled in (("run1/M3/1", 7), ("small-1/M6/1", 2), ("run2/M3/1", 30)):
            books.units[unit] = {"settled": settled * spend.USD}
        books.open = {"r1": {"unit": "run1/M3/1", "nano": spend.USD}, "r2": {"unit": "run2/M3/1", "nano": 5 * spend.USD}}
        for unit in ("run1/M6/1", "small-1/M6/1", "run20/M6/1", "never-begun/M6/1"):
            self.assertEqual(books.share(unit), (20 * spend.USD, 10 * spend.USD), unit)
        self.assertEqual(books.share("run2/M6/9"), (80 * spend.USD, 35 * spend.USD))

    def test_k2_p4_07_a_run_ends_at_its_share(self):
        """The first run is refused at its own share although the cap of both has room."""
        with mock.patch.object(spend, "OTHER_CAP", 7 * spend.USD):
            for number in range(1, 9):
                result, _ = self.simulated("M6", number)
                status = spend.Ledger().status()
                self.assertLessEqual(status["settled"] + status["reserved"], 7)
                if result["reason"] == "budget refused":
                    break
        self.assertEqual((result["stops_run"], result["reason"]), (True, "budget refused"))
        self.assertGreater(status["left"], 90)


def alive(pid):
    """Whether this process runs, on Windows."""
    found = subprocess.run(["tasklist", "/fi", f"PID eq {pid}", "/fo", "csv", "/nh"], capture_output=True, creationflags=0x08000000).stdout
    return f'"{pid}"'.encode() in found  # bytes: its words are not UTF-8


class Subscription(Case):
    """The subscription's channel, first event by event and then with processes for client and relay."""
    GOOD = {"tools": ["mcp__k2__act", "mcp__k2__finish"], "mcp_servers": [{"name": "k2", "status": "connected"}], "model": "claude-opus-5-6",
            "apiKeySource": "none"}

    def talk(self, unit, proven=True):
        self.box, self.answers = queue.Queue(), queue.Queue()
        talk = serve.Talk(unit.tools, self.box, queue.Queue(), self.answers, unit.note, self.clock)
        talk.proven = proven
        return talk

    @staticmethod
    def asks(number, name="act", given=None, call=None):
        """The client's request with this number, for the call with the id toolu_<number>."""
        return "asked", {"jsonrpc": "2.0", "id": number, "method": "tools/call", "params": {
            "name": name, "arguments": given or {}, "_meta": {serve.CALL: call or f"toolu_{number}"}}}

    @staticmethod
    def says(*content, why="tool_use", whole=True):
        """The events of a reply, up to its end or only nearly."""
        reply = {"id": f"msg_{next(NUMBERS)}", "stop_reason": why, "content": [
            block | {"name": block["name"] if block.get("name") == "Bash" else serve.PREFIX + block["name"]} if "name" in block else block for block in content]}
        events = list(fakes.stream(reply, spend.MODEL))
        return [("report", {"type": "stream_event", "event": event}) for event in (events if whole else events[:-1])]

    def carried(self, *script, task="M1", cancelled=(), **more):
        """Plays what the client reports and asks, in this order, until the script is over, which is the end "no reply"."""
        self.setUp()
        unit = self.unit(task, **more)
        talk = self.talk(unit)
        talk.cancelled |= set(cancelled)
        for one in script:
            for item in one if isinstance(one, list) else [one]:
                self.box.put(item)
        self.box.put(("gone", "the script is over"))
        result = unit.played(lambda: (unit.begin(), talk.until(unit)))
        self.said = {}
        while not self.answers.empty():
            answer = json.loads(self.answers.get())
            self.said[answer["id"]] = answer["result"]
        return result

    def test_the_protocol_in_both_eras(self):
        talk = self.talk(self.unit())

        def ask(method, number=1, modern=True, **params):
            if modern:
                params["_meta"] = {serve.META + "protocolVersion": serve.MODERN}
            return talk.answer({"jsonrpc": "2.0", "id": number, "method": method, "params": params}, None)
        found = ask("server/discover")["result"]
        self.assertEqual((found["resultType"], found["supportedVersions"][0], found["capabilities"], found["_meta"][serve.META + "serverInfo"]),
                         ("complete", "2026-07-28", {"tools": {}}, serve.INFO))
        tools = ask("tools/list")["result"]
        self.assertEqual(([tool["name"] for tool in tools["tools"]], tools["resultType"], tools["cacheScope"]), (["act", "finish"], "complete", "private"))
        self.assertEqual(tools["tools"][0], {"name": "act", "description": driver.TOOLS["act"]["description"],
                                             "inputSchema": driver.TOOLS["act"]["input_schema"]})
        self.assertEqual(ask("initialize", modern=False, protocolVersion="2025-06-18")["result"],
                         {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": serve.INFO})
        self.assertEqual(ask("initialize", modern=False, protocolVersion="1999-01-01")["result"]["protocolVersion"], "2025-11-25")
        self.assertEqual(set(ask("tools/list", modern=False)["result"]), {"tools"})
        self.assertEqual(ask("ping", modern=False)["result"], {})
        self.assertEqual(ask("resources/list")["error"]["code"], -32601)
        error = talk.answer({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {
            "_meta": {serve.META + "protocolVersion": "2027-01-01"}}}, None)["error"]
        self.assertEqual((error["code"], error["data"]["requested"], error["data"]["supported"][0]), (-32022, "2027-01-01", "2026-07-28"))
        self.assertIsNone(talk.answer({"jsonrpc": "2.0", "method": "notifications/initialized"}, None))
        for message in ([], "x", {"id": 1, "method": "ping"}, {"jsonrpc": "2.0", "id": 1}):
            self.assertEqual(talk.answer(message, None)["error"]["code"], -32600)

    def test_r4_02_a_call_is_bound_to_its_block_and_not_to_its_place(self):
        press_r, press_f = act(press("R"))[1], act(press("F"))[1]
        first, second = self.says(used(1), used(2, given=press_r)), self.says(used(3, given=press_f))
        early = first[:len(first) // 2], first[len(first) // 2:]
        for script in ([first, self.asks(1), self.asks(2), second, self.asks(3)], [self.asks(2), self.asks(1), first, self.asks(3), second],
                       [first, self.asks(2), self.asks(1), second, self.asks(3)], [early[0], self.asks(2), early[1], self.asks(1), second, self.asks(3)]):
            result = self.carried(*script)
            self.ends(result, "no reply")  # the script was over
            self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"]), (["U", "F"], 2, 1))
            self.assertEqual({number: said["isError"] for number, said in self.said.items()}, {1: False, 2: True, 3: False})
        # What the client gives with a call is not looked at: the reply says it.
        self.carried(self.says(used(1)), self.asks(1, given=press_r))
        self.assertEqual(self.program.turns(), ["U"])
        for script, turns in (([first, self.asks(1), self.asks(2), self.asks(4, call="toolu_1")], ["U"]),
                              ([first, self.asks(1), self.asks(2), first], ["U"])):
            result = self.carried(*script)
            self.assertIn(result["reason"], ("channel failure", "unusable reply"))
            self.assertEqual(self.program.turns(), turns)

    def test_r4_03_only_a_reply_that_came_to_its_end_is_served(self):
        for reply, reason in ((self.says(used(1), why="max_tokens"), "no reply"), (self.says(used(1), why="refusal"), "refusal by the model"),
                              (self.says(used(1), whole=False), "no reply"), (self.says(used(1), why="schema_enforcement_failed"), "no reply"),
                              (self.says(used(1), why="end_turn"), "unusable reply"), (self.says(used(1), used(1)), "unusable reply"),
                              (self.says(used(1) | {"id": ""}), "unusable reply"), (self.says({"type": "text"}, used(1)), "unusable reply"),
                              (self.says({"type": "thinking", "thinking": "x"}, used(1)), "unusable reply"),
                              (self.says({"type": "redacted_thinking"}, used(1)), "unusable reply")):
            for script in ((reply, self.asks(1)), (self.asks(1), reply)):
                self.ends(self.carried(*script), reason)
                self.assertEqual((self.program.done, [said["isError"] for said in self.said.values()]), ([], [True] * len(self.rows("decision"))))
        # A reply that broke off is gone with its calls, and the next one counts.
        self.carried(self.says(used(1), whole=False), self.says(used(2, given=act(press("R"))[1])), self.asks(2))
        self.assertEqual(self.program.turns(), ["R"])
        for event in ({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "x"}}, {},
                      {"type": "message_start", "message": {"id": "m", "model": "claude-haiku-5-5"}}):
            self.ends(self.carried(("report", {"type": "stream_event", "event": event}), self.says(used(1)), self.asks(1)), "channel failure")
            self.assertEqual(self.program.done, [])

    CUT = "Your reply was cut off; nothing was done."
    OVER = "report", {"type": "result", "subtype": "success", "is_error": False}

    @staticmethod
    def answered(*numbers):
        """The client's report that the solver got an answer to these calls."""
        return "report", {"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": f"toolu_{number}", "is_error": True, "content": "The client says why."} for number in numbers]}}

    @staticmethod
    def quota(status, **more):
        return "report", {"type": "rate_limit_event", "rate_limit_info": {"status": status, "resetsAt": 1798534800, "rateLimitType": "five_hour",
                                                                     "overageStatus": "rejected", "overageDisabledReason": "out_of_credits",
                                                                     "isUsingOverage": False} | more}  # as the client of run 1 said it

    def filled(self, script):
        for one in script:
            for item in one if isinstance(one, list) else [one]:
                self.box.put(item)

    def silent(self, *script, **more):
        """Plays the script, after which the client says nothing more, and time passes."""
        self.setUp()
        unit = self.unit(**more)
        talk = self.talk(unit)
        self.filled(script)
        real = self.box.get

        def get(timeout):
            try:
                return real(block=False)
            except queue.Empty:
                self.clock.sleep(timeout)
                raise
        with mock.patch.object(self.box, "get", get):
            return unit.played(lambda: (unit.begin(), talk.until(unit)))

    def test_k2_r1_01_a_request_of_a_reply_that_was_thrown_away_gets_its_words(self):
        """One decision, nothing pressed, and the unit goes on, whether the request comes before the end of the reply or after it."""
        after = self.says(used(8, given=act(press("R"))[1])), self.asks(8)
        left = "Left: 14 decisions, 80 actions, 14 minutes."
        for why, words in (("max_tokens", f"{self.CUT}\n{left}"), ("model_context_window_exceeded", f"{self.CUT}\n{left}"), ("schema_enforcement_failed", left)):
            self.setUp()  # what the other channel says to such a reply
            unit = self.unit()
            unit.played(lambda: (unit.begin(), self.assertEqual(self.answer(unit, {"stop_reason": why, "content": [used(1)]}), [words])))
            for calls in ((1,), (1, 2)):
                reply, asked = self.says(*map(used, calls), why=why), [self.asks(number) for number in calls]
                for script in ((reply, asked), (asked, reply), (reply[:-3], asked, reply[-3:])):
                    with self.subTest(why, calls=calls, first=script[0][0][0]):
                        result = self.carried(*script, *after)
                        self.ends(result, "no reply")  # the script was over
                        self.assertEqual((self.program.turns(), result["used"]["decisions"]), (["R"], 2))
                        self.assertFalse(self.said.pop(8)["isError"])
                        self.assertEqual({number: (one["isError"], one["content"]) for number, one in self.said.items()},
                                         {number: (True, [{"type": "text", "text": words}]) for number in calls})
                        self.ends(self.silent(*script), "minutes used up")  # it waits for the solver, and for nothing else
                        self.assertEqual(self.program.done, [])

    def test_k2_r1_01_a_request_of_a_reply_that_broke_off_is_answered(self):
        """The client had begun with the call when the stream broke off, and asks the solver again."""
        broken, after = self.says(used(1), whole=False), self.says(used(2, given=act(press("R"))[1]))
        for script in ((self.asks(1), broken, after), (broken, self.asks(1), after), (broken, after[:1], self.asks(1), after[1:]), (broken, after, self.asks(1))):
            result = self.carried(*script, self.asks(2))
            self.ends(result, "no reply")
            self.assertEqual((self.program.turns(), result["used"]["decisions"]), (["R"], 1))
            self.assertEqual({number: one["isError"] for number, one in self.said.items()}, {1: True, 2: False})

    def test_k2_r1_01_such_a_call_may_be_taken_back_and_the_turn_may_end_with_it(self):
        reply, after = self.says(used(1), why="max_tokens"), (self.says(used(2)), self.asks(2))
        result = self.carried(self.asks(1), reply, *after, cancelled=[1])
        self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"], set(self.said)), (["U"], 2, 0, {2}))
        for script in ((reply, self.OVER, self.asks(1)), (reply, self.asks(1), self.OVER), (self.asks(1), reply, self.OVER)):
            result = self.carried(*script, *after)
            self.ends(result, "no reply")
            self.assertEqual((self.program.turns(), result["used"]["decisions"], set(self.said)), (["U"], 2, {1, 2}))
            self.assertEqual([row["text"].split("\n")[0] for row in self.rows("told")][1:3], [self.CUT] * 2)

    def test_k2_r1_01_a_cut_off_reply_on_the_last_decision_keeps_nobody_waiting(self):
        """The unit has ended, and its questions follow in the same conversation, in which the request may still come."""
        reply, words = self.says(used(1), why="max_tokens"), self.says({"type": "text", "text": "I look."}, why="end_turn")
        for script in ((reply, self.OVER, self.asks(1)), (self.asks(1), reply), (reply, self.asks(1))):
            self.setUp()
            unit = self.unit(limits={"decisions": 1})
            talk = self.talk(unit)
            self.filled([*script, words, self.OVER])

            def asks(message):
                port = serve.Words(unit.in_time, unit.ids)
                talk.until(port)
                self.said = port.said
                raise Stop("no reply", "one question is enough")
            self.ends(unit.played(lambda: (unit.begin(), talk.until(unit)), asks), "decisions used up")
            self.assertEqual((self.said, talk.asked, self.program.done), (["I look."], [], []))
            answer = json.loads(self.answers.get(block=False))
            self.assertEqual((answer["id"], answer["result"]["isError"], len(answer["result"]["content"])), (1, True, 1))

    def test_k2_r1_01_a_call_that_the_client_answers_itself_waits_for_nobody(self):
        both, last = self.says(used(1), used(2)), (self.says(used(3, given=act(press("F"))[1])), self.asks(3))
        for script in ((both, self.asks(1), self.answered(1, 2)), (both, self.answered(2), self.asks(1)), (both[:-1], self.answered(2), both[-1:], self.asks(1)),
                       (both, self.asks(1))):  # the last one goes on without a word of it
            result = self.carried(*script, *last)
            self.ends(result, "no reply")  # the script was over
            self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"], set(self.said)), (["U", "F"], 2, 1, {1, 3}))
        self.ends(self.silent(both, self.asks(1), self.answered(1, 2)), "minutes used up")
        # The only call of a reply too. A request that comes for it all the same does nothing: the solver was told something else.
        one, late = self.says(used(1)), self.asks(1)
        for script in ((one, self.answered(1), *last), (one, *last), (one, self.answered(1), late, *last), (one, last[0], late, last[1]),
                       (one, last[0][:1], late, last[0][1:], last[1]), (one, *last, late)):
            result = self.carried(*script)
            self.ends(result, "no reply")
            self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"]), (["F"], 2, 1))
            self.assertEqual({number: said["isError"] for number, said in self.said.items()}, {3: False} | ({1: True} if late in script else {}))
        self.ends(self.carried(one, self.answered(1), *last, limits={"decisions": 1}), "decisions used up")
        self.assertEqual(self.program.done, [])

    def test_k2_r1_05_a_used_up_quota_ends_the_wait_at_once(self):
        """The same stop as a lost client: a long unit pauses, and the wait is charged to nobody."""
        reset, turn = time.strftime("%Y-%m-%d %H:%M UTC", time.gmtime(1798534800)), (self.says(used(1)), self.asks(1))
        for script, decisions in (((self.quota("rejected"),), 0), ((*turn, self.quota("rejected")), 1),
                                  ((self.quota("allowed"), *turn, self.quota("allowed_warning"), self.quota("rejected")), 1)):
            for long, kind in ((False, "infrastructure"), (True, "paused")):
                result = self.silent(*script, long=long)
                self.ends(result, "no reply", kind)
                self.assertIn(reset, result["note"])
                self.assertIn("five_hour", result["note"])
                self.assertEqual((result["used"]["decisions"], len(self.program.turns())), (decisions, decisions))
                self.assertLess(self.clock.now, 15)
        result = self.play(self.unit(long=True), finish())  # after the reset it goes on where it was
        self.ends(result, "finish", "finished")
        self.assertEqual(result["used"], {"decisions": 2, "actions": 1})
        for odd in ({"resetsAt": None}, {"resetsAt": "soon"}, {"resetsAt": 10**30}, {"resetsAt": -1}, {"rateLimitType": None}):
            self.ends(self.silent(self.quota("rejected", **odd), long=True), "no reply", "paused")

    def test_k2_r1_05_what_is_no_used_up_quota_changes_nothing(self):
        turn, odd = (self.says(used(1)), self.asks(1)), [("report", {"type": "rate_limit_event"} | more) for more in (
            {}, {"rate_limit_info": None}, {"rate_limit_info": "x"})]
        for notice in (self.quota("allowed"), self.quota("allowed_warning"), *odd):
            self.ends(self.silent(notice), "minutes used up")  # a solver may think as long as its time lasts
            self.ends(self.silent(notice, *turn, notice), "minutes used up")
            self.assertEqual(self.program.turns(), ["U"])
        # A reply that begins after the notice, or a better notice, shows that the solver still gets an answer.
        self.ends(self.silent(self.quota("rejected"), *turn), "minutes used up")
        self.assertEqual(self.program.turns(), ["U"])
        self.ends(self.silent(self.quota("rejected"), self.quota("allowed")), "minutes used up")
        # A reply that is on its way may be silent for a while and still come to its end.
        result = self.silent(turn[0][:3], self.quota("rejected"), long=True)
        self.ends(result, "no reply", "paused")
        self.assertGreater(self.clock.now, 60)
        self.assertEqual(result["used"]["decisions"], 0)

    def test_k2_r1_05_a_result_that_says_429_pauses(self):
        failed = "report", {"type": "result", "subtype": "success", "is_error": True, "api_error_status": 429, "result": "You have hit your limit."}
        for script, said in (((failed,), "429"), ((self.quota("rejected"), failed), "five_hour")):
            for long, kind in ((False, "infrastructure"), (True, "paused")):
                result = self.silent(*script, long=long)
                self.ends(result, "no reply", kind)
                self.assertIn(said, result["note"])
                self.assertEqual(result["used"], {"decisions": 0, "actions": 0})
                self.assertLess(self.clock.now, 5)

    def test_r4_10_a_cancelled_and_a_foreign_call_count_like_any_other(self):
        result = self.carried(self.asks(1), self.says(used(1)), self.says(used(2, given=act(press("R"))[1])), self.asks(2), cancelled=[1])
        self.assertEqual((self.program.turns(), result["used"]["decisions"], set(self.said)), (["R"], 2, {2}))
        foreign = used(1, "Bash", {"command": "dir"})
        result = self.carried(self.says(foreign), self.says(used(2)), self.asks(2))
        self.assertEqual((self.program.turns(), result["used"]["decisions"], result["refused"]), (["U"], 2, 1))
        for last in ([self.asks(1), self.says(used(1))], [self.says(foreign)]):  # on the last decision they end the unit
            result = self.carried(*last, self.says(used(2)), self.asks(2), cancelled=[1], limits={"decisions": 1})
            self.ends(result, "decisions used up")
            self.assertEqual(self.program.done, [])

    def test_r4_07_the_client_proves_what_it_is(self):
        unit, good = self.unit(), self.GOOD
        for report in (good, good | {"tools": [*good["tools"], "EndConversation"]}, good | {"apiKeySource": "oauth"}):
            talk = self.talk(unit, False)
            talk.begins(report)
            self.assertTrue(talk.proven)
        for change in ({"tools": [*good["tools"], "Bash"]}, {"tools": good["tools"][:1]}, {"tools": [*good["tools"], "mcp__k2__note"]},
                       {"mcp_servers": []}, {"mcp_servers": [*good["mcp_servers"], {"name": "x", "status": "connected"}]},
                       {"mcp_servers": [{"name": "k2", "status": "failed"}]}, {"model": "claude-sonnet-5-6"},
                       {"apiKeySource": "ANTHROPIC_API_KEY"}, {"apiKeySource": None}):
            with self.assertRaisesRegex(Stop, "channel failure"):
                self.talk(unit, False).begins(good | change)
        for name in (None, "", 5):  # a call that does not name its block
            talk = self.talk(unit)
            message = self.asks(1)[1]
            message["params"]["_meta"][serve.CALL] = name
            self.assertRaisesRegex(Stop, "channel failure", talk.block, message)
        self.assertRaisesRegex(Stop, "channel failure", self.talk(unit, False).block, self.asks(1)[1])

    def test_a_client_that_goes_silent_ends_the_unit(self):
        """Each wait has an end: for the tools, for the reply of a call, and for the call of a reply."""
        for proven, script in ((True, [self.asks(1)]), (True, self.says(used(1))), (False, [])):
            self.setUp()
            unit = self.unit()
            talk = self.talk(unit, proven)
            talk.turning = True
            for item in script:
                self.box.put(item)
            real = self.box.get

            def get(timeout):
                self.clock.sleep(timeout)
                return real(block=False)
            with mock.patch.object(self.box, "get", get):
                self.ends(unit.played(lambda: (unit.begin(), talk.until(unit))), "channel failure")
            self.assertLess(self.clock.now, serve.PATIENCE + 10)
            self.assertEqual(self.program.done, [])

    def test_the_client_is_started_with_nothing_else(self):
        flags = serve.flags(self.unit(long=True).tools, Path("c"))
        for name, value in (("--tools", ""), ("--setting-sources", "user"), ("--permission-mode", "dontAsk"), ("--model", spend.MODEL),
                            ("--allowedTools", "mcp__k2__act,mcp__k2__finish,mcp__k2__note")):
            self.assertEqual(flags[flags.index(name) + 1], value)
        self.assertLessEqual({"--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--no-session-persistence",
                              "--include-partial-messages"}, set(flags))

    class Real:
        """The real time for the processes, in which the fake program loses none."""
        monotonic, time = staticmethod(time.monotonic), staticmethod(time.time)

        @staticmethod
        def sleep(seconds):
            pass

    def client(self, turns, era="modern", unit=None, deaf=False, init=None, late=None):
        """Plays with real processes for the client and its server, and answers the result."""
        folder = self.folder / "client"
        folder.mkdir(exist_ok=True)
        (folder / "turns.json").write_text(json.dumps({"turns": turns, "era": era, "deaf": deaf, "init": init or {}, "late": late or {}}), encoding="utf-8")
        given = ([sys.executable, "-B", str(ROOT / "tests" / "fakes.py")],
                 surroundings.environment(folder, {}) if sys.platform == "win32" else dict(os.environ), folder)
        unit = unit or self.unit(clock=self.Real)
        with mock.patch.object(serve, "PATIENCE", 10**6):  # a full machine starts them slowly
            trial = serve.prove(*given, unit.tools)
            return serve.play(unit, *given, trial)

    def gone(self, pid):
        """Whether the process ends in the time that a full machine may take."""
        until = time.monotonic() + Subscription.LONG
        while alive(pid):
            if time.monotonic() > until:
                return False
            time.sleep(0.05)
        return True
    LONG = 120

    # A shim: it only starts the real client, here one that writes down who it is, and that ends by itself only when the test takes back
    # what it wrote. So a test that fails, or is ended, leaves nothing asleep.
    INNER = ("import os, sys, time; open(sys.argv[1], 'w').write(str(os.getpid()))\n"
             "while os.path.exists(sys.argv[1]): time.sleep(0.2)")
    SHIM = f"import subprocess, sys; subprocess.run([sys.executable, '-c', {INNER!r}, 'inner'])"

    def inner(self, folder, until=None):
        until = time.monotonic() + self.LONG
        while not (folder / "inner").exists() or not (pid := (folder / "inner").read_text()):
            self.assertLess(time.monotonic(), until)
            time.sleep(0.05)
        self.addCleanup(lambda: alive(int(pid)) and os.kill(int(pid), 9))  # this test had started it
        return int(pid)

    @unittest.skipUnless(sys.platform == "win32", "a job is a thing of Windows")
    def test_r5_5_a_client_ends_with_all_that_it_started(self):
        folder, other = self.folder / "client", self.folder / "other"
        folder.mkdir()
        other.mkdir()
        own = subprocess.Popen([sys.executable, "-c", self.INNER, "inner"], cwd=other)  # a client that somebody else runs
        self.addCleanup(own.wait)
        self.addCleanup(own.kill)
        stranger = self.inner(other)
        command = [sys.executable, "-c", self.SHIM]
        with serve.client(command, dict(os.environ), folder, driver.tools(False), "A prompt.", lambda *_, **__: None):
            pid = self.inner(folder)
        self.assertTrue(self.gone(pid), "what the shim started is still there")
        self.assertTrue(alive(stranger))
        (folder / "inner").unlink()
        code = f"""
import os, sys, time
from pathlib import Path
sys.path.insert(0, {str(FOLDER)!r})
import driver, serve
with serve.client({command!r}, dict(os.environ), Path({str(folder)!r}), driver.tools(False), "A prompt.", lambda *_, **__: None):
    time.sleep(900)
"""
        killed = subprocess.Popen([sys.executable, "-B", "-c", code])
        self.addCleanup(killed.wait)
        self.addCleanup(killed.kill)
        pid = self.inner(folder)
        killed.kill()
        self.assertTrue(self.gone(pid), "a killed driver leaves its client")
        self.assertTrue(alive(stranger))

    def given(self):
        """What the client was given: the prompt and the kinds of the blocks of each message."""
        return [(row["prompt"], [block["type"] for block in row["message"]]) for row in map(
            json.loads, (self.folder / "client" / "given.jsonl").read_text(encoding="utf-8").splitlines())]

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
                # The trial knows nothing of the unit; the greeting comes before the first picture; the questions are last.
                prompt = (self.folder / "client" / "prompt.txt").read_text(encoding="utf-8")
                self.assertEqual([row for row in self.given() if row[0] != prompt], [(serve.TRIAL[0], ["text"])])
                self.assertEqual([kinds for text, kinds in self.given() if text == prompt], [
                    ["text"], ["image", "text"], ["text"], ["text"], ["image", "text"], ["image", "text"], ["text"], ["text"]])  # the last one is the form
                self.assertEqual([row["moment"] for row in self.rows("answer")], ["the first turn", "the first surprise", "the task", "the end"])
                self.assertEqual({row["text"] for row in self.rows("answer")}, {"I look.", fakes.REPORT})
                self.assertEqual(len(self.rows("trial")[0]["reports"]) > 0, True)

    def test_r4_07_a_client_that_is_not_ours_gets_nothing_of_the_unit(self):
        for change in ({"tools": ["Bash"]}, {"model": "claude-sonnet-5-6"}, {"apiKeySource": "ANTHROPIC_API_KEY"}, {"mcp_servers": []}):
            with self.subTest(change):
                self.setUp()
                unit = self.unit(clock=self.Real)
                with self.assertRaisesRegex(Stop, "channel failure"):
                    self.client([[finish()]], unit=unit, init=change)
                self.assertEqual((self.given(), self.rows(), self.program.calls), ([(serve.TRIAL[0], ["text"])], [], ()))
        self.setUp()  # and if it is another one when the unit begins, no picture goes out and the program never starts
        self.ends(self.client([[finish()]], late={"tools": ["Bash"]}), "channel failure")
        self.assertEqual([kinds for _, kinds in self.given()], [["text"], ["text"]])
        self.assertNotIn("open", self.program.calls)

    def test_a_large_picture_keeps_nobody_waiting(self):
        """The client asks its server before it reads what the driver says, and it may never read an answer."""
        noise = window.png(os.urandom(4 * driver.SIZE[0] * driver.SIZE[1]), *driver.SIZE)
        self.ends(self.client([[finish()]], unit=self.unit(faults={"see 1": noise}, clock=self.Real)), "finish", "finished")
        self.setUp()

        class Hurried(self.Real):  # from the answer to the first call on each look at the clock costs a minute
            skew = step = 0

            @classmethod
            def monotonic(cls):
                cls.skew += cls.step
                return time.monotonic() + cls.skew
        unit = self.unit(faults={"see 2": noise}, clock=Hurried)
        tell = unit.tell

        def told(*given):
            answer = tell(*given)
            Hurried.step = 60 if self.program.done else 0
            return answer
        unit.tell = told
        self.ends(self.client([[act(press("U"))]], unit=unit, deaf=True), "minutes used up", "solver")
        self.assertEqual((self.program.turns(), len(self.rows("no answer")), self.rows("answer")), (["U"], 1, []))

    def test_what_ends_a_unit_with_a_client(self):
        for turns, reason in ((["gone"], "no reply"), (["refusal"], "refusal by the model")):
            with self.subTest(reason):
                self.setUp()
                self.ends(self.client(turns), reason)
                self.assertEqual(self.program.done, [])
        self.setUp()  # a used-up quota is a pause of a long unit
        self.ends(self.client(["gone"], unit=self.unit(long=True, clock=self.Real)), "no reply", "paused")
        self.ends(self.client([[finish()]], unit=self.unit(long=True, clock=self.Real)), "finish", "finished")


class Channels(Case):
    def carried(self, name, unit, turns):
        """The turns, brought by this channel: over a connection that costs nothing, or by the fake client."""
        if name == "subscription":
            return Subscription.client(self, turns, unit=unit)
        bill, line = iter(range(1, 100)), fakes.Connection(turns)

        def send(asked):
            line.request("POST", "/v1/messages", json.dumps(asked).encode(), {})
            return json.loads(line.read1(0) + line.read1(0)), {"id": f"r{next(bill)}", "nano": 1, "known": 1, "stop": None, "scope": None}
        line.read1 = lambda _: (line.data, setattr(line, "data", b""))[0]
        return paid.play(unit, send)

    def test_both_channels_play_the_same_turns_alike(self):
        """K2-P4-10: the same replies give the same words, pictures, counts, questions and end, whoever carries them."""
        turns = [[act(press("U"), press("R"))], [], [act(press("F")), act(press("D"))], "cut", [act(click(5_000, 0))], [["undo", {}]],
                 [act(CLOSE)], [act(press("L"))], [finish()]]
        found = []
        for name in ("paid", "subscription"):
            self.setUp()
            unit = self.unit("M4", clock=Subscription.Real)
            result = self.carried(name, unit, turns)
            self.ends(result, "finish", "finished")
            kinds = ("told", "seen", "decision", "refused", "input", "became", "exit", "opened", "moment", "end", "question", "answer")
            changing = ("before", "n", "at", "active", "head", "reply", "ids", "minutes", "seen", "on")
            found.append([{name: [event[:-1] for event in value] if name == "events" else value for name, value in row.items() if name not in changing}
                          for row in self.rows(*kinds)])
        self.assertEqual(*found)
        self.assertEqual(result["used"], {"decisions": 9, "actions": 5})

    def test_both_channels_end_a_list_at_a_preview(self):
        """The same three replies: a list with a preview in it, a reply with two calls, and the commit. What the channel itself says of
        the pictures that it carried fits what each decision names."""
        turns = [[act(PREVIEW, COMMIT, press("U"))], [act(press("R"), PREVIEW, COMMIT), act(COMMIT)], [act(COMMIT)], [finish()]]
        found = []
        for name in ("paid", "subscription"):
            self.setUp()
            unit = self.unit("M4", clock=Subscription.Real)
            self.program.slow = 0  # that clock lets no time pass
            result = self.carried(name, unit, turns)
            self.ends(result, "finish", "finished")
            self.assertEqual(self.program.turns(), ["R", "P2"])
            rows, carried = Previews.chain(self), None
            for row in rows.values():
                if row["kind"] == "asked":
                    carried = row["picture"]
                elif row["kind"] == "client" and row["report"]["type"] == "user":
                    carried = next((part["data"] for part in row["report"]["message"]["content"][0]["content"] if part["type"] == "image"), carried)
                elif row["kind"] == "decision" and carried:
                    self.assertEqual(row["on"]["frame"], carried)
            self.assertTrue(carried)
            found.append([(row["text"].split("\n")[0], row["frame"]) for row in rows.values() if row["kind"] == "told"])
        self.assertEqual(*found)
        self.assertEqual([said for said, _ in found[0]][1:], [
            f"1 done; 2 not done; 3 not done. {UNSEEN}", f"1 done; 2 done; 3 not done. {UNSEEN}", "Nothing was done: a reply has one call.",
            "1 done."])


def canon(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()


class Host:
    """The program's half of the private record as J3 has to speak it: a row for all that it does, and at the end its own count of what
    began. `lost` are rows, by their kind and their number of this kind, that get their `seq` and never arrive; work that is `untold` is
    counted at its admission and has no row at all."""

    def __init__(self, write, launch, lost=()):
        self.write, self.launch, self.lost = write, launch, lost
        self.works, self.rows, self.last, self.told = {"dispatch": 0, "job": 0}, 0, "", []

    def row(self, kind, **fields):
        self.rows, self.told = self.rows + 1, [*self.told, kind]
        body = {"at": time.perf_counter_ns(), "from": "host", "kind": kind, "launch": self.launch, "seq": self.rows, **fields}
        self.last = record.sha(canon(body))
        if (kind, self.told.count(kind)) not in self.lost:
            self.write(canon(body) + b"\n")

    def work(self, kind, fate, opening=1, actions=(), untold=False):
        self.works[kind] += 1
        if untold:
            return
        number = {"id": self.works[kind], "work": kind}
        command = record.sha(actions[0]["command"].encode()) if actions else None
        self.row("begin", **number, command=command, opening=opening)
        for one in actions:
            self.row("action", **number, order=one["order"], state=one["post"])
        self.row("end", **number, fate=fate)

    def stop(self):
        self.row("stop", lost=0)
        self.write(canon({"last": self.last, "rows": self.rows, "works": self.works}) + b"\n")


class Solve:
    """A journal with just what the reader of the stream looks at."""
    EPOCHS, MODEL = itertools.count(1), fakes.FULL

    def __init__(self, folder):
        self.path, self.epoch = folder / "journal", next(self.EPOCHS)
        folder.mkdir(parents=True, exist_ok=True)
        if not self.path.exists():
            self.add({"record": "command_session", "epoch": self.epoch, "identity": self.MODEL, "start": record.sha(b"solved"), "session": folder.name})
        else:
            self.add({"record": "command_epoch", "epoch": self.epoch})
        frames = self.frames()
        self.genesis, self.order = record.sha(canon(frames[0])), sum("transaction" in frame for frame in frames)

    def frames(self):
        data, at, found = self.path.read_bytes(), 0, []
        while at < len(data):
            size = struct.unpack_from("<I", data, at)[0]
            found.append(json.loads(data[at + 8:at + 8 + size]))
            at += size + 40
        return found

    def add(self, frame):
        text = canon(frame)
        with open(self.path, "ab") as file:
            file.write(struct.pack("<II", len(text), len(text) ^ 0xFFFFFFFF) + text + record.hashlib.sha256(text).digest())

    def turn(self, name):
        self.order += 1
        done = {"command": f"{name}#{self.order}", "order": self.order, "post": record.sha(f"{name} {self.order}".encode()), "row": "twist.apply"}
        self.add({"record": "command_action", "transaction": done})
        return done


class Recorded(fakes.Program):
    """The fake program with a solve that the reader can read. It starts and ends as window.py does it, and tells the record what it does."""
    lost, untold, silent_end = (), False, False
    shows = False  # whether it says at once that the result of a turn stands on the screen

    def open(self):
        self.host, line = None, self.record.launch()
        if line:
            self.host = Host(getattr(line, "write", lambda data, end=getattr(line, "end", None): os.write(end, data)), line.launch, self.lost)
        self.line, self.solve = line, Solve(self.journal.parent)
        answer = super().open()
        if self.host:
            self.host.row("opening", opening=1, genesis=self.solve.genesis, epoch=self.solve.epoch)
            self.host.work("job", "failed", untold=self.untold)
        return answer

    def turns(self):
        return [frame["transaction"]["command"].split("#")[0] for frame in (self.solve.frames() if self.journal.exists() else []) if "transaction" in frame]

    def turn(self, name):
        done = self.solve.turn(name)
        if self.host:
            self.host.work("dispatch", "committed", actions=[done])
            if self.shows:
                place = {"epoch": 1, "id": 1, "row": done["order"], "frame": done["order"]}
                self.host.row("handed", id=done["order"], opening=1, order=done["order"])
                self.host.row("done", id=done["order"], state=done["post"])
                self.host.row("frame", **place, actions=1, order=done["order"])
                self.host.row("delivery", **place)

    def do(self, action, until):
        done = super().do(action, until)
        if not self.running:
            self.ends()
        return done

    def ends(self):
        if self.host and not self.silent_end:
            self.host.row("closing", opening=1)
            self.host.stop()
        self.host = None
        if self.line:
            self.line.close()
        self.line = None
        self.record.exit(self.code)

    def close(self):
        if self.running:
            self.ends()
        return super().close()


class Straight:
    """A line without pipe and thread: what the program hands over is heard before it does anything more."""

    def __init__(self, launch, hear):
        self.launch, self.write, self.thread, self.close = launch, hear, mock.Mock(is_alive=lambda: False), lambda: None


def verdict(stream, ends, folders):
    """What the record's reader says, 0, 2 or 4, by the rules that c600-k2-judge has for the form of the stream and for its ends. The real
    one is asked too if M600_K2_JUDGE names its program, and has to say the same."""
    def rule():
        *lines, rest = stream.read_bytes().split(b"\n")
        rows, before = [json.loads(line) for line in lines[1:]], record.sha(lines[0])
        for number, (line, row) in enumerate(zip(lines[1:], rows), 1):
            if (row["n"], row["prev"], canon(row)) != (number, before, line):
                return 2
            before = record.sha(line)
        if rest:
            return 2
        kept, at, before = json.loads(ends.read_bytes()), 0, {number: record.sha(line) for number, line in enumerate(lines)}
        if kept["header"] != json.loads(lines[0]) or len(kept["solves"]) != len(folders):
            return 4
        for number, launch in enumerate(kept["launches"], 1):
            heads, begun, last = {"driver": [0, ""], "host": [0, ""]}, {"dispatch": 0, "job": 0}, None
            while last != "exit":
                if at == len(rows) or rows[at]["body"]["launch"] != number:
                    return 4
                body = rows[at]["body"]
                if (last is None) != (body["kind"] == "launch"):
                    return 2
                head, stopped, last, at = heads[body["from"]], last == "stop", body["kind"], at + 1
                head[:] = [head[0] + 1, record.sha(canon(body))]
                begun[body.get("work", "job")] += last == "begin"
                if body["seq"] != head[0] or last == "launch" and body["nonce"] != launch["nonce"] or last == "exit" and (
                        not stopped or body["code"] != launch["exit"]):
                    return 4
            if heads != {name: [one["rows"], one["last"]] for name, one in launch["producers"].items()} \
                    or [at, before[at]] != [launch["rows"], launch["last"]] or begun != launch["works"]:
                return 4
        opened = [row["body"]["genesis"] for row in rows if row["body"]["kind"] == "opening"]
        for folder, solve in zip(folders, kept["solves"]):
            frames = Solve.frames(mock.Mock(path=folder / "journal"))
            if record.sha(canon(frames[0])) != solve["genesis"] or record.sha((folder / "journal").read_bytes()) != solve["journal"] \
                    or sum("transaction" not in frame for frame in frames[solve["start"]:]) != opened.count(solve["genesis"]):
                return 4
        return 0 if at == len(rows) else 4
    said, real = rule(), os.environ.get("M600_K2_JUDGE")
    if real:
        done = subprocess.run([real, "evidence", str(stream), "--ends", str(ends), *map(str, folders)], capture_output=True, text=True, timeout=300)
        assert done.returncode == said, (done.returncode, said, done.stderr)
    return said


class Private(Case):
    """private_record.py. What must never happen, by the numbers of its brief: 1 the solver's side gets to the record, or it holds more than
    digests and numbers; 2 a decision is tied to a picture that the solver had not received; 3 an action that was left out at a preview is
    done later, or lost without a word; 4 the ends agree with the stream because one was copied from the other; 5 the ledger, the limits or
    what the solver reads change; 6 a record that cannot be written passes for one that was kept, or the unit goes on without it; 7 without a record anything is different."""

    def setUp(self):
        super().setUp()
        place = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(place.cleanup)
        self.root = Path(place.name).resolve() / "records"
        self.root.mkdir()

    def recorded(self, task="M1", kept=True, **more):
        """A unit with a record of its own, as play.py puts them together."""
        recorder = private_record.Record(self.root, "run1.M1.1.evidence", self.folder / "evidence", {
            "build": "a" * 64, "fixture": "c" * 64, "unit": f"run1/{task}/1"}, {"kernel": "k", "identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
        with mock.patch.object(fakes, "Program", Recorded):
            unit = self.unit(task, recorder=recorder if kept else None, **more)
        self.program.record = recorder if kept else mock.Mock(launch=lambda: None)
        return unit

    def place(self, segment=1):
        return next(self.root.glob(f"run1.M1.1.evidence-{segment}-*"))

    def choices(self, *kinds, segment=1):
        """The bodies of the driver's own rows, whose chain has to hold."""
        head, *lines = (self.place(segment) / "choices.jsonl").read_bytes().splitlines()
        self.assertEqual(json.loads(head)["format"], "c600-k2-choices-1")
        before, found = record.sha(head), []
        for number, line in enumerate(lines, 1):
            row = json.loads(line)
            self.assertEqual((row["n"], row["prev"], canon(row)), (number, before, line))
            before = record.sha(line)
            found.append(row["body"])
        return [body for body in found if not kinds or body["kind"] in kinds]

    def read(self, segment=1, folders=None, stream=None):
        return verdict(stream or self.place(segment) / "stream.jsonl", self.folder / "evidence" / f"ends-{segment}.json",
                       folders or sorted(path.parent for path in self.world.rglob("journal")))

    def states(self):
        return [row["state"] for row in self.rows("record")]

    def straight(self):
        """From here on the program's rows are heard at once, so that a test knows when the record is lost."""
        patch = mock.patch.object(private_record, "Line", Straight)
        patch.start()
        self.addCleanup(patch.stop)

    def lose(self):
        """The record is lost, and no row of the unit is written just then: the program hands over a text."""
        self.program.host.row("closing", opening="quiet")
        self.assertTrue(self.program.record.lost)

    # -- 1 --

    def test_1_the_record_holds_digests_and_numbers(self):
        words = "The Secret of /home/ada, and C:\\Users\\Ada"
        unit = self.recorded(long=True)
        self.play(unit, act({"do": "type", "text": words}, press("U")), ["note", {"text": words}], act(click(5_000, 0)), finish(words))
        self.assertEqual(self.states(), ["began", "kept"])
        for name in ("stream.jsonl", "choices.jsonl"):
            for line in (self.place() / name).read_bytes().splitlines()[1:]:
                for field, value in json.loads(line)["body"].items():
                    self.assertTrue(type(value) in (int, type(None)) or re.fullmatch(r"[0-9a-f]{64}|[a-z]+", value), (field, value))
        for path in [*self.place().iterdir(), self.folder / "evidence" / "ends-1.json"]:
            for text in (words, words[4:10], str(self.root), str(self.folder), "Users", "toolu_", "msg_"):
                self.assertNotIn(json.dumps(text)[1:-1].encode(), path.read_bytes(), path.name)

    def test_1_what_the_program_hands_over_is_no_text(self):
        """A path, a name or a sentence in a row of the program ends the record before it is written down."""
        for field in ("C:\\Users\\Ada", "/home/ada", "Quiet corner", "quiet", "f" * 65, ["a"], {"a": 1}, True, 1.5):
            with self.subTest(field):
                self.setUp()
                unit = self.recorded()
                self.play(unit, lambda: self.program.host.row("closing", opening=field) or finish())
                self.assertEqual(self.states(), ["began", "lost"])
                self.assertNotIn(json.dumps(field).encode(), (self.place() / "stream.jsonl").read_bytes())
        self.setUp()  # nor in the name of a field, nor in what it counted itself, which goes into the ends
        unit = self.recorded()
        self.play(unit, lambda: self.program.host.row("closing", opening=1, quiet=1) or finish())
        self.assertEqual(self.states(), ["began", "lost"])
        for word in ({"last": "quiet"}, {"works": {"quiet": 1}}, {"rows": "quiet"}):
            self.setUp()
            unit = self.recorded()

            def stop(host):
                host.write(canon({"last": host.last, "rows": host.rows, "works": host.works} | word) + b"\n")
            with mock.patch.object(Host, "stop", stop):
                self.ends(self.play(unit, finish()), "finish", "finished")
            self.assertEqual(self.states(), ["began", "lost"])
            self.assertNotIn(b"quiet", (self.folder / "evidence" / "ends-1.json").read_bytes())

    def test_1_a_look_at_an_earlier_state_is_a_row_like_any_other(self):
        """`past` of renderer/bridge/host/src/evidence.rs: the frame that showed an earlier state, that state's place and its digest (M2, M11)."""
        unit = self.recorded()
        past = {"epoch": 1, "id": 2, "row": 3, "frame": 4, "order": 5, "state": record.sha(b"an earlier state")}
        self.ends(self.play(unit, lambda: self.program.host.row("past", **past) or act(press("U")), finish()), "finish", "finished")
        self.assertEqual(self.states(), ["began", "kept"])
        bodies = [json.loads(line).get("body", {}) for line in (self.place() / "stream.jsonl").read_bytes().splitlines()]
        self.assertEqual([{name: body[name] for name in past} for body in bodies if body.get("kind") == "past"], [past])

    def test_1_every_word_that_the_host_writes_is_a_word_of_the_record(self):
        """Read from the host's own source and from the judge's table, so that nobody forgets the next new row: one unknown word ends a good unit."""
        source = (ROOT / "renderer" / "bridge" / "host" / "src" / "evidence.rs").read_text(encoding="utf-8")
        body = source[source.index("fn body(&self"):source.index("/// The record of this launch")]
        lists = re.findall(r"const (?:KINDS|FATES): \[&str; \d+\] =\s*\[([^\]]*)\]", source)
        words = set(re.findall(r'"([^"]*)"', body + " ".join(lists)))
        kinds = set(re.findall(r'\("(\w+)",\s*(?:vec!|own|frame\()', body))
        self.assertEqual((len(lists), len(kinds) >= 21, kinds >= {"past", "look", "rows", "action", "begin", "delivery", "stop"}), (2, True, True), kinds)
        self.assertEqual(sorted(words - private_record.WORDS), [])
        readme = (ROOT / "rust" / "c600-k2-judge" / "README.md").read_text(encoding="utf-8")
        tables = re.findall(r"^\| `?[Kk]ind`? \|.*\n\|[ -|]+\|\n((?:\|.*\n)+)", readme, re.M)
        rows = [line.split("|")[1:4] for table in tables if "`delivery`" in table or "`launch`" in table for line in table.splitlines()]
        judged = {word for row in rows for word in re.findall(r"`(\w+)`", row[0])}
        self.assertGreater(judged, {"launch", "exit", "delivery", "actions"})
        self.assertEqual(sorted(judged - private_record.WORDS), [])
        self.assertLessEqual(kinds - judged, {"past"})  # the judge has no word for that one yet

    # -- 2 --

    def test_2_a_look_is_no_delivery_and_finish_delivers_nothing(self):
        self.ends(self.play(self.recorded(), act(press("U")), [], act(click(5_000, 0)), finish()), "finish", "finished")
        self.assertEqual([(row["look"], row["frame"]) for row in self.choices("look")], list(enumerate([row["frame"] for row in self.rows("seen")], 1)))
        self.assertEqual([(row["delivery"], row["look"]) for row in self.choices("delivery")], [(1, 1), (2, 2)])
        self.assertEqual([(row["decision"], row["delivery"], row["handed"]) for row in self.choices("decision")], [(1, 1, 1), (2, 1, 2), (3, 1, 2), (4, 1, 2)])  # no channel says here that it carried the second one
        self.assertEqual([row["kind"] for row in self.choices()][-2:], ["decision", "look"])
        rows = {row["n"]: row["kind"] for row in self.rows()}
        for body in self.choices("look", "delivery", "decision", "press"):  # each names its row of the evidence
            self.assertEqual(rows[body["row"]], {"look": "seen", "delivery": "told", "press": "input"}.get(body["kind"], body["kind"]))

    def talked(self, *script, faults=None):
        """The subscription's channel, with what its client says: `see` is its report that the solver got the picture of these turns."""
        unit, box, answers = self.recorded(faults=faults), queue.Queue(), queue.Queue()
        self.talk = serve.Talk(unit.tools, box, queue.Queue(), answers, unit.note, self.clock)
        self.talk.proven = True
        for one in [*script, ("gone", "the script is over")]:
            for item in one if isinstance(one, list) else [one]:
                box.put(item)
        unit.played(lambda: (unit.begin(), self.talk.until(unit)))
        return [(row["delivery"], row["handed"]) for row in self.choices("decision")]

    @staticmethod
    def see(*content):
        return "report", {"type": "user", "message": {"role": "user", "content": [{"type": "tool_result", "content": list(content)}]}}

    def test_2_an_answer_that_the_client_threw_away_was_not_delivered(self):
        """The client takes its call back while the program works on it. The picture was taken and handed over, and nobody got it."""
        image = {"type": "image", "mimeType": "image/png", "data": base64.b64encode(fakes.picture("U")).decode()}
        script = [Subscription.asks(1), Subscription.says(used(1)), self.see(image), Subscription.says(used(2, "finish", finish()[1])), Subscription.asks(2, "finish")]
        self.assertEqual(self.talked(*script), [(1, 1), (2, 2)])
        for said in ([], [self.see({"type": "text", "text": "The call was cancelled."})], [self.see(image | {"data": base64.b64encode(fakes.picture()).decode()})]):
            self.setUp()
            script[2:3] = [said]
            self.assertEqual(self.talked(*script, faults={"do 1": lambda: self.talk.cancelled.add(1)}), [(1, 1), (1, 2)])

    def test_2_a_request_that_was_lost_delivered_nothing(self):
        """The decision after it names the picture of the request that was answered."""
        unit, turns, asked = self.recorded(), iter([[act(press("U"))], None, [finish()]]), []

        def send(body):
            asked.append(body)
            turn = next(turns)
            if turn is None:
                raise spend.NoReply("lost")
            return fakes.reply(turn, next(NUMBERS)), {"id": "r", "nano": 1, "known": 1, "stop": None, "scope": None}
        self.ends(paid.play(unit, send), "finish", "finished")
        self.assertEqual([(row["delivery"], row["handed"]) for row in self.choices("decision")], [(1, 1), (2, 2)])
        self.setUp()  # and a request that carried another picture than the last one ties the decision to neither
        unit, turns = self.recorded(), iter([[act(press("U"))], [finish()]])
        with mock.patch.object(paid, "picture", lambda messages: record.sha(fakes.picture())):
            self.ends(paid.play(unit, send), "finish", "finished")
        self.assertEqual([(row["delivery"], row["handed"]) for row in self.choices("decision")], [(1, 1), (1, 2)])

    def test_2_both_channels_say_what_they_carried(self):
        for name in ("paid", "subscription"):
            with self.subTest(name):
                self.setUp()
                unit = self.recorded(clock=Subscription.Real)
                result = Channels.carried(self, name, unit, [[act(press("U"))], [], [act(press("R")), act(press("F"))], [finish()]])
                self.ends(result, "finish", "finished")
                self.assertEqual([(row["delivery"], row["handed"]) for row in self.choices("decision")], [(1, 1), (2, 2), (2, 2), (3, 3)])
                self.assertEqual((result["record"], self.read()), ("kept", 0))

    # -- 3 --

    def test_3_what_was_left_out_at_a_preview_is_written_down_and_never_done(self):
        unit = self.recorded()
        self.play(unit, act(press("U"), PREVIEW, COMMIT, press("R")), act(COMMIT), finish())
        self.assertEqual(self.program.done, [press("U"), PREVIEW, COMMIT])
        self.assertEqual([(row["kind"], row["decision"]) for row in self.choices("press", "dropped")],
                         [("press", 1), ("press", 1), ("dropped", 1), ("press", 2)])
        self.assertEqual([row["actions"] for row in self.choices("dropped")], [2])
        self.assertEqual(self.told[2][1].split("\n")[0], f"1 done; 2 done; 3 not done; 4 not done. {UNSEEN}")
        self.assertEqual([(row["press"], row["outcome"], row["events"]) for row in self.choices("pressed")], [(1, "done", 2), (2, "done", 2), (3, "done", 2)])
        self.assertEqual(self.read(), 0)

    def test_the_form_of_the_choices_is_the_one_in_the_head_of_the_file(self):
        """Who reads them builds on that text: the names of each kind and of the header, and how rows and launches are counted."""
        self.play(self.recorded("M4"), act(press("U"), PREVIEW, COMMIT), act(CLOSE), act({"do": "wait", "ms": 5}), finish())
        rows, table = self.choices(), dict(re.findall(r"^    ([a-z]+) {3,}((?:[a-z]+, )+[a-z]+) {3,}", private_record.__doc__.split("Every body has")[1], re.M))
        self.assertEqual(sorted(table), ["decision", "delivery", "dropped", "look", "press", "pressed"])
        self.assertEqual({row["kind"]: sorted(row) for row in rows}, {
            kind: sorted([*names.split(", "), "at", "from", "kind", "launch", "seq"]) for kind, names in table.items()})
        header = json.loads((self.place() / "choices.jsonl").read_bytes().split(b"\n")[0])
        self.assertIn("{" + ", ".join(f'"{name}"' for name in sorted(header)) + "}", private_record.__doc__)
        self.assertEqual(header["attempt"], record.sha(b"run1.M1.1.evidence-1"))
        for launch in (1, 2):
            found = [row["seq"] for row in rows if row["launch"] == launch]
            self.assertEqual(found, list(range(1, len(found) + 1)))
        self.assertEqual([launch for launch, _ in itertools.groupby(row["launch"] for row in rows)], [1, 2])
        for kind in ("look", "delivery", "decision", "press"):
            self.assertEqual([row[kind] for row in rows if row["kind"] == kind], list(range(1, sum(row["kind"] == kind for row in rows) + 1)))
        self.assertEqual([(row["kind"], row["press"]) for row in rows if "press" in row], [(kind, press) for press in range(1, 5) for kind in ("press", "pressed")])
        self.assertEqual([(row["outcome"], row["events"] > 0) for row in rows if row["kind"] == "pressed"][-1], ("done", False))
        for before, row in itertools.pairwise(rows):
            if row["kind"] == "delivery":
                self.assertEqual((before["kind"], row["look"]), ("look", before["look"]))

    # -- 4 --

    def test_4_a_whole_record_is_read_as_one(self):
        self.ends(self.play(self.recorded("M4"), act(press("U"), press("R")), act(CLOSE), act(press("F")), finish()), "finish", "finished")
        kept = json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())
        self.assertEqual([(launch["exit"], launch["works"]) for launch in kept["launches"]], [(0, {"dispatch": 2, "job": 1}), (0, {"dispatch": 1, "job": 1})])
        self.assertEqual([(solve["start"], solve["length"], solve["frames"], solve["session"], solve["kernel"]) for solve in kept["solves"]], [(0, 3, 5, "session", "k")])
        self.assertEqual((self.read(), len({launch["nonce"] for launch in kept["launches"]})), (0, 2))

    def test_4_each_launch_names_the_customisation_file_that_it_started_with(self):
        """The driver reads the file itself, before each start: the program's own rows of it (`overlay`) are held against that."""
        unit, file = self.recorded("M4"), self.world / "overlay" / "overlay.json"
        file.parent.mkdir(exist_ok=True)

        def changed():
            file.write_bytes(b"the solver's own")
            return act(CLOSE)
        self.ends(self.play(unit, act(press("U"), press("R")), changed, act(press("F")), finish()), "finish", "finished")
        kept = json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())
        self.assertEqual([launch["overlay"] for launch in kept["launches"]], [None, record.sha(b"the solver's own")])

    def test_4_a_copy_that_the_program_keeps_is_no_solve(self):
        """The program keeps copies of solves in a solve's folder: the start, the solve before it, a recovery. No row tells of what is in them."""
        record = self.recorded().record
        real = {"session", "previous", "notes/start", "session/mine", f"session/recovery-{'a' * 63}"}
        for name in real | {"session/start", "session/previous", f"session/recovery-{'a' * 64}", "previous/start"}:
            (self.world / name).mkdir(parents=True, exist_ok=True)
            (self.world / name / "journal").write_bytes(b"")
        self.assertEqual(set(record.journals()), real)

    def test_4_a_solve_of_another_model_is_no_record(self):
        """The judge is told the program's identity: a journal that says another one is not held against it, and the record is lost."""
        with mock.patch.object(Solve, "MODEL", fakes.FULL | {"model_id": "other"}):
            self.ends(self.play(self.recorded(), act(press("U")), finish()), "finish", "finished")
        self.assertEqual(self.states()[-1], "lost")

    def test_4_what_is_missing_is_missed(self):
        """Work that no row tells of, rows that did not arrive, a last row and a launch that are gone, and a folder in the place of another."""
        for change in ({"untold": True}, {"lost": (("end", 1),)}, {"lost": (("stop", 1),)}, {"silent_end": True}):
            with self.subTest(change):
                self.setUp()
                with mock.patch.multiple(Recorded, **change):
                    self.ends(self.play(self.recorded(), act(press("U")), finish()), "finish", "finished")
                self.assertEqual((self.states(), self.read()), (["began", "kept"], 4))
        self.setUp()
        self.play(self.recorded("M4"), act(press("U")), act(CLOSE), finish())
        whole, other = (self.place() / "stream.jsonl").read_bytes().splitlines(), self.folder / "other"
        second = next(number for number, line in enumerate(whole) if b'"kind":"launch"' in line and number > 1)
        for lines in (whole[:-1], whole[:second], whole[:1], whole + self.chained(whole, {"at": 1, "from": "driver", "kind": "launch", "launch": 3, "nonce": "0" * 64, "seq": 1})):
            other.write_bytes(b"".join(line + b"\n" for line in lines))
            self.assertEqual(self.read(stream=other), 4)
        self.assertEqual(self.read(), 0)
        for folder in (self.folder / "exchanged" / "session", self.folder / "empty" / "session"):  # the same turn, or none, in another solve
            solve = Solve(folder)
            solve.turn("U") if "exchanged" in str(folder) else None
            self.assertEqual(self.read(folders=[folder]), 4)

    @staticmethod
    def chained(lines, body):
        return [canon({"body": body, "n": len(lines), "prev": record.sha(lines[-1])})]

    def test_4_the_ends_are_not_copied_from_the_stream(self):
        """A row that the writer drops without a word, of either side and before it had a number there, is in the ends all the same."""
        for kind in ("launch", "opening", "begin", "end", "closing", "stop", "exit"):
            with self.subTest(kind):
                self.setUp()
                real = private_record.Chain.put

                def put(chain, body):
                    return None if body["kind"] == kind else real(chain, body)
                with mock.patch.object(private_record.Chain, "put", put):
                    self.play(self.recorded(), act(press("U")), finish())
                self.assertEqual(self.read(), 2 if kind == "launch" else 4)
        for kind in ("decision", "press"):  # these two the unit counts by itself
            self.setUp()
            real = private_record.Record.heard

            def heard(kept, one, *given):
                return None if one == {"press": "input"}.get(kind, kind) else real(kept, one, *given)
            with mock.patch.object(private_record.Record, "heard", heard):
                result = self.play(self.recorded(), act(press("U")), finish())
            self.assertEqual((self.states(), result["record"]), (["began", "lost"], "lost"))

    # -- 5 and 7 --

    def test_5_with_and_without_a_record_the_solver_gets_the_same(self):
        """To the last second, where each result stands at once. For one that does not the unit with a record waits (test_r5)."""
        self.straight()
        self.enterContext(mock.patch.object(Recorded, "shows", True))
        turns = [act(press("U"), PREVIEW, COMMIT), [], act(COMMIT), "cut", act(click(5_000, 0)), act(CLOSE), finish()]
        found = []
        for kept in (True, False):
            self.setUp()
            result = self.play(self.recorded("M4", kept=kept), *turns)
            rows = [{name: value for name, value in row.items() if name not in ("before", "n", "at", "seen", "on", "reply", "ids", "ready", "journal", "record", "head", "files")}
                    for row in self.rows() if row["kind"] != "record"]
            found.append((self.told, rows, result["used"], result["refused"], result["minutes"], self.program.done))
            self.assertEqual("record" in result, kept)
        self.assertEqual(*found)
        self.assertEqual((self.rows("record"), list(self.root.iterdir()), list((self.folder / "evidence").glob("ends*"))), ([], [], []))

    # -- 6 --

    def test_6_a_segment_that_the_evidence_never_named_is_not_taken_for_one(self):
        """The disk or the driver fails between the segment's folder and the row that says it. The next driver uses the same number."""
        for fault in (OSError(28, "full"), Died()):
            for row in range(1, 4):  # the heads of both files, and the ends
                with self.subTest(fault=type(fault).__name__, row=row):
                    self.setUp()
                    calls, real, ends = [], private_record.Chain.add, private_record.replaced

                    def met(step, *given):
                        calls.append(step)
                        if len(calls) == row:
                            raise fault
                        return step(*given)
                    with mock.patch.object(private_record.Chain, "add", lambda chain, one: met(real, chain, one)), \
                            mock.patch.object(private_record, "replaced", lambda *given: met(ends, *given)):
                        try:
                            self.play(self.recorded(long=True), act(press("U")))
                        except Died:
                            pass
                    result = self.play(self.recorded(long=True), act(press("U")), finish())
                    self.ends(result, "finish", "finished")
                    named = [folder.name for folder in self.root.iterdir()]
                    self.assertEqual((sum(name.startswith("run1.M1.1.evidence-1-") for name in named), sum(name.startswith("left-") for name in named)), (1, 1), named)
                    self.assertEqual(result["record"], "kept")
                    self.assertEqual(self.read(), 0)

    def test_every_word_that_the_program_can_write_is_known_here(self):
        """One word more in the program's rows, and the first of them would end the record of a unit."""
        source = (ROOT / "renderer/bridge/host/src/evidence.rs").read_text(encoding="utf-8")
        rows = source[source.index("fn body(&self, launch: u64)"):source.index("pub(crate) struct Record {")]
        said = set(re.findall(r'\(\s*"([a-z_]+)"', rows))
        for name in ("KINDS", "FATES"):
            said |= set(re.findall(r'"([a-z_]+)"', re.search(rf"const {name}: .*?=\s*\[(.*?)\];", source, re.DOTALL)[1]))
        self.assertLessEqual({"layout_press", "dispatch", "density", "superseded"}, said)
        self.assertEqual(said - private_record.WORDS, set())

    def test_r5_a_wait_that_is_given_up_is_given_up_once(self):
        """A program that never says that a result stands costs its ten seconds once and not before each action."""
        self.straight()
        began = []

        class Never(Recorded):
            def do(self, action, until):
                began.append(self.clock.now)
                done = super().do(action, until)
                if len(began) == 1:
                    self.host.row("handed", id=1, opening=1, order=1)
                return done
        with mock.patch.object(sys.modules[__name__], "Recorded", Never):
            self.play(self.recorded(), act(press("R"), click(1, 1), click(2, 2)), finish())
        self.assertAlmostEqual(began[1] - began[0], driver.SETTLE + driver.RESULT, delta=0.1)
        self.assertAlmostEqual(began[2] - began[1], driver.SETTLE, delta=0.1)

    def test_6_a_segment_that_cannot_begin_is_none(self):
        recorder = private_record.Record(self.root, "run1.M1.1.evidence", self.folder / "evidence", {"build": "a" * 64}, {}, self.world)
        recorder.goes_on = True
        before = mock.Mock(numbers={}, segment=0, starts={}, resumes=False)
        with mock.patch.object(recorder, "new", side_effect=OSError(28, "full")), mock.patch.object(private_record, "Before", return_value=before) as read:
            said = recorder.begin([])
        self.assertEqual((said["state"], said["segment"], recorder.segment), ("open", 0, 0))
        read.assert_called_once_with([], goes_on=True)  # it counts the rows as the unit does

    def test_r5_the_next_press_waits_until_the_last_result_stands(self):
        """Two turns in one list. The judge asks of every commit that its result stood on the screen before the next one came."""
        for shows, least, most in ((3.0, 3.0 - driver.SETTLE, 3.1 - driver.SETTLE), (0.0, 0.0, 0.1), (None, driver.SOON, driver.SOON + 0.1), (99.0, driver.RESULT, driver.RESULT + 0.1),
                                         ("begun", driver.RESULT, driver.RESULT + 0.1), ("unkept", 0.0, 0.0),
                                         ("slow", 3.1 - driver.SETTLE, 3.3 - driver.SETTLE)):  # its commit lands at 2 seconds, is handed over at 2.1 and stands at 3.1
            with self.subTest(shows=shows):
                self.setUp()
                pressed, due, later, clock = [], [], [], self.clock

                class Late(Recorded):
                    def do(self, action, until):
                        pressed.append(clock.now)
                        return super().do(action, until)

                    def turn(self, name):
                        if shows == "slow":
                            done, number = self.solve.turn(name), {"id": self.host.works["dispatch"] + 1, "work": "dispatch"}
                            self.host.works["dispatch"] += 1
                            self.host.row("begin", **number, command=None, opening=1)
                            later.extend([(clock.now + 2.0, "action", number | {"order": done["order"], "state": done["post"]}), (clock.now + 2.05, "end", number | {"fate": "committed"}),
                                          (clock.now + 2.1, "handed", {"id": done["order"], "opening": 1, "order": done["order"]})])
                            due.append((clock.now + 3.1, done["order"]))
                            return
                        super().turn(name)
                        if shows == "begun":  # another commit goes on and nobody hears of its end
                            self.host.works["dispatch"] += 1
                            self.host.row("begin", id=self.host.works["dispatch"], work="dispatch", command=None, opening=1)
                        elif shows not in (None, "unkept"):
                            order = self.solve.order
                            self.host.row("handed", id=order, opening=1, order=order)
                            due.append((clock.now + shows, order))
                            self.tick()

                    def tick(self):
                        while later and later[0][0] <= clock.now and self.host:
                            _, kind, fields = later.pop(0)
                            self.host.row(kind, **fields)
                        while due and due[0][0] <= clock.now and self.host:
                            order = due.pop(0)[1]
                            place = {"epoch": 1, "id": 1, "row": order, "frame": order}
                            self.host.row("delivery", **place | {"frame": 0})  # another frame says nothing of it
                            self.host.row("done", id=order, state="a" * 64)
                            self.host.row("frame", **place, actions=1, order=order)
                            self.host.row("delivery", **place)

                sleep = clock.sleep

                def slept(seconds):
                    sleep(seconds)
                    self.program.tick()

                with mock.patch.object(sys.modules[__name__], "Recorded", Late), mock.patch.object(clock, "sleep", slept), \
                        mock.patch.object(private_record, "Line", Straight):  # the pipe's thread knows nothing of the test's clock
                    self.play(self.recorded(kept=shows != "unkept"), act(press("R"), press("U")), finish())
                self.assertEqual(len(pressed), 2)
                waited = pressed[1] - pressed[0] - driver.SETTLE
                self.assertTrue(least - 1e-6 <= waited <= most + 1e-6, waited)

    def test_r5_what_the_programs_rows_say_of_a_result(self):
        """The rows of one launch say nothing of another's commit, and a result needs its own revision, adopted, on a frame that was delivered."""
        def told(*rows, soon=False):
            results = private_record.Results()
            for row in rows:
                results.row({"launch": 1, **row})
            why = results.waits()
            results.forget()
            self.assertIsNone(results.waits())
            return why is None or why == private_record.UNHANDED and not soon
        place = {"epoch": 1, "id": 1, "row": 5, "frame": 7}
        whole = [{"kind": "action", "order": 4}, {"kind": "handed", "id": 9, "order": 4}, {"kind": "done", "id": 9},
                 {"kind": "frame", **place, "actions": 3, "order": 9}, {"kind": "delivery", **place}]
        self.assertTrue(told(*whole))
        self.assertTrue(told(*whole[:1]))  # nothing was handed to the screen, and by now it would have been
        self.assertFalse(told(*whole[:1], soon=True))
        for left in range(1, 5):
            self.assertFalse(told(*whole[:left], *whole[left + 1:]) and left > 1, left)
        for at, wrong in ((2, {"id": 8}), (3, {"actions": 2}), (3, {"order": 8}), (4, {"frame": 6}), (4, {"launch": 2})):
            self.assertFalse(told(*whole[:at], whole[at] | wrong, *whole[at + 1:]), (at, wrong))
        self.assertFalse(told(*whole, {"kind": "begin", "work": "dispatch", "id": 2}))
        self.assertFalse(told({"kind": "begin", "work": "dispatch", "id": 2}, *whole[:1]))  # too early to say that nothing will be handed over
        self.assertTrue(told(*whole, {"kind": "begin", "work": "job", "id": 2}))  # a long check: the solver may go on beside it
        self.assertTrue(told(*whole[:2], {"kind": "begin", "work": "dispatch", "id": 2}, {"kind": "stop"}))
        self.assertFalse(told(*whole[:2], {"kind": "stop", "launch": 2}))

    def test_6_nothing_is_pressed_or_answered_after_a_row_that_could_not_be_written(self):
        """Wherever the disk is full, from the folder to the last seal. A unit that had finished by then has finished all the same."""
        self.straight()
        found = set()
        for step in itertools.count(0):
            self.setUp()
            count, then, over = itertools.count(1), [], []

            def full(real):
                def call(*given, **more):
                    if next(count) == step:
                        then.append((len(self.told), list(self.program.done), len(self.program.calls)))
                        raise OSError(28, "No space left on the device C:\\private")
                    return real(*given, **more)
                return call
            unit, made = self.recorded("M4"), {True: full(Path.mkdir), False: Path.mkdir}
            with mock.patch.object(private_record.Chain, "add", full(private_record.Chain.add)), \
                    mock.patch.object(Path, "mkdir", lambda path, *given, **more: made[self.root in path.parents](path, *given, **more)), \
                    mock.patch.object(private_record, "replaced", full(spend.replaced)), \
                    mock.patch.object(private_record.Chain, "seal", full(private_record.Chain.seal)):
                result = self.play(unit, act(press("U"), press("F")), act(CLOSE), act(press("R")), lambda: over.append(1) or finish(),
                                   ask=lambda *_: over.append(2) or "Fine.")
            if step and not then:
                break
            if not step:
                self.ends(result, "finish", "finished")
                self.assertEqual((result["record"], self.states(), over[:2]), ("kept", ["began", "kept"], [1, 2]))
                continue
            self.ends(result, "finish" if over else "incomplete evidence", "finished" if over else "infrastructure")
            self.assertEqual((result["record"], self.states().count("lost"), "kept" in self.states(), 2 in over), ("lost", 1, False, False), step)
            self.assertEqual((len(self.told), self.program.done), then[0][:2], step)  # nothing more went in, and nothing more was said
            self.assertFalse({"do", *["open"] * (not then[0][2])} & set(self.program.calls[then[0][2]:]), step)  # nor is the program started for nothing
            self.assertEqual(self.program.turns(), [action["key"] for action in self.program.done if action["key"] != "F4"])
            self.assertNotIn("No space", json.dumps(self.rows("record")))
            found.add((result["reason"], len(self.program.done)))
        self.assertGreater(step, 40)
        self.assertEqual(found, {*(("incomplete evidence", done) for done in range(5)), ("finish", 4)})

    def test_6_a_lost_record_costs_no_further_request(self):
        """Wherever the loss falls, what was sent is booked, what was not sent costs nothing, and the ledger stops neither unit nor run."""
        self.straight()
        reserve = spend.Ledger._reserve

        def reserved(ledger, *given):
            if (name := reserve(ledger, *given)) == "r2":
                self.lose()
            return name
        for name, faults, second, sent, still, done, reason in (
                ("in an action", {"do 1": self.lose}, act(press("R")), 1, [], 1, "incomplete evidence"),
                ("before the request leaves", {}, act(press("R")), 1, [], 1, "incomplete evidence"),
                ("before the line stands", {"connect 2": self.lose}, act(press("R")), 1, ["r2"], 1, "incomplete evidence"),
                ("while the solver thinks", {"messages 2": self.lose}, act(press("R")), 2, [], 1, "incomplete evidence"),
                ("before a reply without a call", {"messages 2": self.lose}, None, 2, [], 1, "incomplete evidence"),
                ("before the last reply", {"messages 2": self.lose}, finish(), 2, [], 1, "finish")):
            with self.subTest(name):
                self.setUp()
                spend.Ledger().create()
                unit = self.recorded("M6", faults=faults)
                line = fakes.Connection([[act(press("U"))], [second] if second else [], [act(press("F"))], [finish()]], faults)
                with mock.patch.object(spend.Ledger, "_reserve", reserved if not faults else reserve):
                    result = paid.play(unit, paid.channel(unit, "the-key", line))
                self.ends(result, reason, "finished" if reason == "finish" else "infrastructure")
                self.assertEqual((result["record"], len(line.bodies), len(self.program.done)), ("lost", sent, done))
                status, booked = spend.Ledger().status(), [row["booked"]["nano"] for row in self.rows("reply")]
                self.assertEqual((len(booked), status["settled"], status["open"], status["reserved"] > 0), (sent, sum(booked) / spend.USD, still, bool(still)))
                self.assertEqual((status["stopped"], status["units"][unit.name]["stopped"]), (None, None))
                self.assertEqual(self.rows("question"), [])

    def test_6_a_lost_record_gives_the_client_no_further_turn(self):
        self.straight()
        unit, began = self.recorded(), []
        self.root.rename(self.root.with_name("gone"))
        self.ends(unit.played(lambda: began.append(1)), "incomplete evidence")
        self.assertEqual((began, self.program.calls.count("open"), self.states()), ([], 0, ["lost"]))  # not even a greeting
        for script in ([Subscription.asks(1), Subscription.says(used(1))],
                       [Subscription.says({"type": "text", "text": "Hm."}, why="end_turn"), ("report", {"type": "result", "subtype": "success"})],
                       [Subscription.says(used(1, "Bash"))]):  # this call the client answers by itself, and would go on
            self.setUp()
            with mock.patch.object(serve.Talk, "begins", lambda *_: self.lose()):
                self.talked(("report", {"type": "system", "subtype": "init"}), *script)
            row = self.rows("result")[0]
            self.assertEqual((row["reason"], row["record"], self.program.done), ("incomplete evidence", "lost", []))
            self.assertTrue(self.talk.answers.empty() and self.talk.messages.empty())
        self.setUp()  # and this end is stronger than a limit that is used up by then
        self.ends(self.play(self.recorded(faults={"do 1": self.lose}, limits={"decisions": 1}), act(press("U"))), "incomplete evidence")
        self.assertEqual((len(self.rows("told")), self.program.done), (1, [press("U")]))

    def test_6_a_unit_whose_record_the_disk_did_not_take_goes_on(self):
        """It rests with an open segment, whether that is found at the pause or at the last seal. A record that contradicts itself is lost, and a driver
        that dies right after it is the last."""
        for step, reason in (("seal", "paused"), ("seal", "lost focus"), ("put", "paused")):
            self.setUp()
            faults = {"do 1": Stop("lost focus")} if reason == "lost focus" else None
            unit = self.recorded(long=True, faults=faults, rest=lambda: bool(self.program.calls.count("do")))
            real = getattr(private_record.Chain, step)

            def fails(chain, *given):
                if step == "seal" or given[0]["kind"] == "pressed":
                    raise OSError
                return real(chain, *given)
            with mock.patch.object(private_record.Chain, step, fails):
                result = self.play(unit, act(press("U")))
            self.assertEqual((result["class"], result["record"], result["stops_run"]), ("paused", "open", False))
            self.assertIn("incomplete evidence", [result["reason"], *(one for one, _ in result["also"])])
            self.ends(self.play(self.recorded(long=True), finish()), "finish", "finished")
        self.setUp()
        unit = self.recorded(long=True)

        def dies():
            self.lose()
            unit.note("trial")
            self.die()
        self.straight()
        self.assertRaises(Died, self.play, unit, act(press("U")), dies)
        self.assertEqual(self.states(), ["began", "lost"])
        self.ends(self.play(self.recorded(long=True), act(press("R"))), "incomplete evidence")
        self.assertEqual((len(self.told), self.program.calls.count("open")), (1, 0))

    def test_6_a_folder_that_is_gone_and_a_file_that_somebody_else_writes_to(self):
        def gone():
            for path in self.place().iterdir():
                path.unlink()
            self.place().rmdir()

        def another():
            with open(self.place() / "stream.jsonl", "ab") as file:
                file.write(b"x")
        self.straight()
        for harm, turns in ((gone, ["U"]), (another, ["U", "R"])):  # the second one is found in the row of the next turn
            self.setUp()
            result = self.play(self.recorded(), act(press("U")), lambda: harm() or act(press("R"), press("F")), finish())
            self.ends(result, "incomplete evidence")
            self.assertEqual((result["record"], self.program.turns(), len(self.told), self.states()), ("lost", turns, 3, ["began", "lost"]))

    def test_6_a_file_and_a_row_have_their_bounds(self):
        unit = self.recorded()
        with mock.patch.object(private_record, "WHOLE", 3_000):
            self.assertEqual(self.play(unit, *[act(press("U"))] * 9, finish())["record"], "lost")
        self.assertTrue(all(path.stat().st_size <= 3_000 for path in self.place().iterdir()))
        self.setUp()
        unit = self.recorded()
        self.play(unit, lambda: self.program.host.row("begin", command="0" * 5_000) or finish())
        self.assertEqual(self.states(), ["began", "lost"])
        self.assertLessEqual(max(map(len, (self.place() / "stream.jsonl").read_bytes().splitlines(True))), 4_096)

    # -- a pause, a kill and what goes on --

    def test_a_clean_pause_goes_on_in_the_chain(self):
        for reason in ("paused", "lost focus"):
            self.setUp()
            faults = {"do 1": Stop("lost focus")} if reason == "lost focus" else None
            self.ends(self.play(self.recorded(long=True, faults=faults, rest=lambda: bool(self.program.done)), act(press("U"))), reason, "paused")
            before = (self.place() / "stream.jsonl").read_bytes(), (self.place() / "choices.jsonl").read_bytes()
            self.assertEqual(self.read(), 0)
            result = self.play(self.recorded(long=True), act(press("R")), finish())
            self.ends(result, "finish", "finished")
            self.assertEqual((self.states(), result["record"], len(list(self.root.iterdir())), self.read()), (["began", "kept", "goes on", "kept"], "kept", 1, 0))
            for name, data in zip(("stream.jsonl", "choices.jsonl"), before):
                self.assertTrue((self.place() / name).read_bytes().startswith(data))
            self.assertEqual([row["decision"] for row in self.choices("decision")], [1, 2, 3])  # each number once
            self.assertEqual([row["look"] for row in self.choices("look")], list(range(1, len(self.rows("seen")) + 1)))

    def test_a_driver_that_dies_leaves_its_segment_to_the_next_one(self):
        """And with half a row at its end, or with the place of one that a power cut left without its text. The next driver mends it and goes on in it."""
        self.straight()
        for torn in (b"", b'{"body":{"at"', bytes(99)):
            self.setUp()
            unit = self.recorded(long=True)

            def talk():
                unit.begin()
                self.answer(unit, act(press("U")))
                self.die()
            self.assertRaises(Died, unit.played, talk)
            stream = self.place() / "stream.jsonl"
            stream.write_bytes(stream.read_bytes() + torn)
            left = {path: path.read_bytes().removesuffix(torn) for path in self.place().iterdir()}
            self.assertIn(self.read(), (2, 4))
            result = self.play(self.recorded(long=True), act(press("R")), finish())
            self.ends(result, "finish", "finished")
            self.assertTrue(all(path.read_bytes().startswith(data) for path, data in left.items()))
            self.assertEqual((self.states(), result["record"], len(list(self.root.iterdir()))), (["began", "goes on", "kept"], "kept", 1))
            mended = self.rows("record")[1]["mended"]
            self.assertEqual((mended["cut"], mended["added"], self.rows("record")[-1]["unseen"]), ({"stream": len(torn), "choices": 0}, 0, [1]))
            ends = json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())
            self.assertEqual([(one["exit"], one["works"]["dispatch"] is None) for one in ends["launches"]], [(None, True), (0, False)])
            self.assertEqual(ends["solves"][0]["start"], 0)  # as when the segment began: the record holds all of the attempt
            self.assertEqual([row["decision"] for row in self.choices("decision")], [1, 2, 3])
            self.assertEqual(self.read(), 4)  # everything fits, and nobody saw the end of the first launch
        self.setUp()  # a unit that cannot go on says that its record was left open
        self.assertRaises(Died, self.play, self.recorded(), self.die)
        result = self.play(self.recorded(), finish())
        self.assertEqual((result["reason"], result["record"], self.states()), ("driver died", "open", ["began", "open"]))

    def paused(self, after=None):
        """A long unit that rests, or whose driver dies right after this row."""
        unit = self.recorded(long=True, rest=lambda: bool(self.program.done))
        real = unit.evidence.put
        unit.evidence.put = lambda kind, **fields: (real(kind, **fields), (kind, fields.get("state")) == after and self.die())[0]
        with contextlib.suppress(Died):
            self.play(unit, act(press("U")))
        self.assertEqual(self.gone, after is not None)

    def sealed(self, name):
        return self.place() / name if name != "ends-1.json" else self.folder / "evidence" / name

    def changed(self, name):
        path = self.sealed(name)
        path.write_bytes(path.read_bytes().replace(b'"seq":1', b'"seq":2').replace(b'"exit":0', b'"exit":1'))

    def test_k2_r1_04_a_sealed_segment_that_is_gone_or_changed_ends_the_unit(self):
        """And not the run. Nothing is opened or told any more, also if the driver died after the seal."""
        files = ("stream.jsonl", "choices.jsonl", "ends-1.json")
        for after in (None, ("record", "kept"), ("result", None)):
            for harm in (*(lambda name=name: self.changed(name) for name in files), *(lambda name=name: self.sealed(name).unlink() for name in files),
                         lambda: shutil.rmtree(self.place())):
                self.setUp()
                self.paused(after)
                harm()
                result = self.play(self.recorded(long=True), finish())
                self.ends(result, "incomplete evidence", "infrastructure")
                self.assertEqual((result["stops_run"], result["record"], self.states()), (False, "lost", ["began", "kept", "lost"]))
                self.assertEqual((self.program.calls, len(self.told), result["used"]["decisions"]), (["neutral", "close"], 1, 1))
                self.assertRaisesRegex(Stop, "the unit has ended", self.recorded, long=True)

    def test_k2_r1_04_a_unit_that_was_recorded_is_recorded_to_its_end(self):
        self.paused()
        result = self.play(self.recorded(long=True, kept=False), finish())
        self.ends(result, "incomplete evidence", "infrastructure")
        self.assertEqual((result["stops_run"], self.program.calls), (False, ["neutral", "close"]))

    def test_k2_r1_04_what_was_sealed_before_a_segment_went_on_has_to_stand_in_it(self):
        for name, harm in itertools.product(("stream.jsonl", "choices.jsonl"), (True, False)):
            self.setUp()
            self.straight()
            self.paused()
            self.assertRaises(Died, self.play, self.recorded(long=True), act(press("R")), self.die)
            self.assertEqual(self.states(), ["began", "kept", "goes on"])
            if harm:
                self.changed(name)
            else:  # what came after the seal may end inside of a row, and the evidence has it still
                self.sealed(name).write_bytes(self.sealed(name).read_bytes()[:-3])
            result = self.play(self.recorded(long=True), finish())
            self.assertEqual((result["reason"], result["record"], self.states()[3:]),
                             ("incomplete evidence", "lost", ["lost"]) if harm else ("finish", "kept", ["goes on", "kept"]))
            if not harm:
                self.assertEqual([row["decision"] for row in self.choices("decision")], [1, 2, 3])

    def test_k2_r1_04_a_file_that_cannot_be_read_just_now_ends_nothing(self):
        self.paused()
        rows, real = len(self.rows()), Path.read_bytes
        with mock.patch.object(Path, "read_bytes", lambda path: real(path) if path.name != "choices.jsonl" else (_ for _ in ()).throw(PermissionError())):
            self.assertRaises(PermissionError, self.recorded, long=True)
        self.assertEqual(len(self.rows()), rows)
        self.assertEqual(self.play(self.recorded(long=True), finish())["record"], "kept")

    def test_k2_r1_04_a_driver_that_died_before_it_went_on_took_nothing_from_the_segment(self):
        self.paused()
        unit = self.recorded(long=True)
        real = unit.evidence.put
        unit.evidence.put = lambda kind, **fields: (real(kind, **fields), self.die())[0]
        self.assertRaises(Died, self.play, unit)
        result = self.play(self.recorded(long=True), finish())
        self.assertEqual((result["reason"], result["record"], self.states(), self.read()), ("finish", "kept", ["began", "kept", "goes on", "kept"], 0))

    def test_k2_r1_06_a_reply_without_its_decision_loses_no_record(self):
        """The record may lack the last decision of the dead driver, of which nothing was done, and the next one counts on from it."""
        self.straight()
        unit = self.recorded(long=True)
        self.assertRaises(Died, unit.played, lambda: (unit.begin(), unit.note("reply", reply=fakes.reply([act(press("U"))], next(NUMBERS))), self.die()))
        result = self.play(self.recorded(long=True), finish())
        self.assertEqual((result["reason"], result["record"], result["used"]["decisions"]), ("finish", "kept", 2))
        self.assertEqual([row["decision"] for row in self.choices("decision")], [2])

    def test_the_launch_without_an_end_is_named_after_a_crash_too(self):
        """The driver outlives the program, closes the segment, and nobody mends anything afterwards: the drill had 23 such cases, and none was named."""
        self.straight()
        unit = self.recorded(long=True, faults={"do 1": driver.Exited(3)})
        self.program.silent_end = True  # a crash: the program says nothing of how it worked
        self.assertEqual(self.play(unit, act(press("U")))["class"], "paused")
        result = self.play(self.recorded(long=True), finish())
        self.assertEqual((result["reason"], result["record"], self.states()), ("finish", "kept", ["began", "kept", "goes on", "kept"]))
        self.assertEqual([row.get("unseen") for row in self.rows("record")], [None, [1], None, [1]])

    def test_a_sealed_segment_that_a_driver_could_not_take_up_is_still_sealed(self):
        """The disk, or a scanner that holds a file for five seconds, kept one driver from it. The next one took it for one that was left open, found rows
        without a program, and ended the unit for good."""
        self.straight()
        self.assertEqual(self.play(self.recorded(long=True, rest=lambda: bool(self.program.done)), act(press("U")))["reason"], "paused")
        for _ in range(2):
            with mock.patch.object(private_record.Record, "again", side_effect=OSError(5, "busy")):
                result = self.play(self.recorded(long=True))
            self.assertEqual((result["class"], result["reason"]), ("paused", "incomplete evidence"))
        result = self.play(self.recorded(long=True), finish())
        self.assertEqual((result["reason"], result["record"], self.states()), ("finish", "kept", ["began", "kept", "open", "open", "goes on", "kept"]))
        self.assertNotIn("mended", self.rows("record")[-2])

    def test_the_launch_without_an_end_is_named_whoever_mended_it(self):
        """Also if the program had closed already, and the driver died before the ends said so; and if the next one died as well, right before its row."""
        self.straight()
        for closed, dies in itertools.product((False, True), (False, True)):
            with self.subTest(closed=closed, dies=dies):
                self.setUp()
                unit = self.recorded(long=True, **{"rest": lambda: bool(self.program.done)} if closed else {})
                with mock.patch.object(private_record.Record, "exit", lambda *given: self.die()) if closed else contextlib.nullcontext():
                    self.assertRaises(Died, self.play, unit, act(press("U")), *() if closed else (self.die,))
                if dies:
                    real = private_record.Record.begin
                    with mock.patch.object(private_record.Record, "begin", lambda *given: (real(*given), self.die())):
                        self.assertRaises(Died, self.play, self.recorded(long=True))
                result = self.play(self.recorded(long=True), finish())
                self.assertEqual((result["reason"], result["record"], self.rows("record")[-1]["unseen"]), ("finish", "kept", [1]))

    def test_a_segment_that_contradicts_the_evidence_is_not_mended(self):
        """Only what a death or a power cut leaves is mended: a missing end. A row that the evidence does not have, a row that was changed, a folder that is gone, or
        another whole line behind the break is somebody's work, and ends the unit. Nothing is written to the record then."""
        self.straight()
        for harm in ("gone", "changed", "one more", "more behind the break", "twice"):
            with self.subTest(harm):
                self.setUp()
                self.assertRaises(Died, self.play, self.recorded(long=True), act(press("U")), self.die)
                path = self.place() / "choices.jsonl"
                lines = path.read_bytes().splitlines(True)
                if harm == "gone":
                    shutil.rmtree(self.place())
                elif harm == "changed":
                    path.write_bytes(b"".join(lines).replace(b'"outcome":"done"', b'"outcome":"undone"'))
                elif harm == "one more":
                    body = json.loads(lines[-1])["body"] | {"kind": "press", "press": 2, "seq": 99}
                    path.write_bytes(b"".join(lines) + canon({"body": {name: body[name] for name in ("at", "from", "kind", "launch", "press", "seq")},
                                                              "n": len(lines), "prev": record.sha(lines[-1][:-1])}) + b"\n")
                elif harm == "more behind the break":
                    path.write_bytes(b"".join(lines[:-2]) + lines[-2][:9] + b"\n" + lines[-1])
                else:
                    shutil.copytree(self.place(), self.root / f"run1.M1.1.evidence-1-{'0' * 32}")
                kept = {one: one.read_bytes() for one in self.root.rglob("*.jsonl")}
                result = self.play(self.recorded(long=True), finish())
                self.ends(result, "incomplete evidence", "infrastructure")
                self.assertEqual((self.states(), result["record"], result["stops_run"]), (["began", "lost"], "lost", False))
                self.assertEqual({one: one.read_bytes() for one in self.root.rglob("*.jsonl")}, kept)

    def test_a_segment_that_lost_all_since_the_last_answer_is_whole_again(self):
        """A power cut takes what was not on the disk yet. The rows of the driver come back from the evidence, each once, however much of them is missing, and
        also if the next driver dies as it puts them back."""
        self.straight()
        for lost, dies in itertools.product((1, 4, 7), (False, True)):
            with self.subTest(lost=lost, dies=dies):
                self.setUp()
                self.assertRaises(Died, self.play, self.recorded(long=True), act(press("U"), press("R")), self.die)
                path = self.place() / "choices.jsonl"
                whole = [{name: value for name, value in body.items() if name != "at"} for body in self.choices()]
                path.write_bytes(b"".join(path.read_bytes().splitlines(True)[:-lost]) + bytes(3))
                if dies:
                    real, puts = private_record.Chain.put, []

                    def put(chain, body):
                        puts.append(body) or len(puts) > 1 and self.die()
                        real(chain, body)
                    with mock.patch.object(private_record.Chain, "put", put):
                        self.assertRaises(Died, self.play, self.recorded(long=True))
                result = self.play(self.recorded(long=True), finish())
                self.assertEqual((result["reason"], result["record"], self.states()), ("finish", "kept", ["began", "goes on", "kept"]))
                self.assertEqual([{name: value for name, value in body.items() if name != "at"} for body in self.choices()][:len(whole)], whole)
                at = [body["at"] for body in self.choices() if body["launch"] == 1]
                self.assertEqual((at, self.read()), (sorted(at), 4))

    def test_a_program_that_crashes_leaves_its_launch_unprovable(self):
        unit = self.recorded()

        def crash():
            self.program.running, self.program.code = False, 3
            self.program.silent_end = True
            self.program.ends()
            return act(press("U"))
        self.ends(self.play(unit, act(press("R")), crash), "crash")
        self.assertEqual((self.states(), self.read()), (["began", "kept"], 4))
        self.assertEqual([launch["exit"] for launch in json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())["launches"]], [3])

    def test_a_program_that_does_not_start_is_a_launch_all_the_same(self):
        self.ends(self.play(self.recorded(faults={"open 1": OSError()})), "driver error")
        self.assertEqual((self.states(), self.read(folders=[self.world / "session"])), (["began", "kept"], 4))
        self.assertEqual([launch["exit"] for launch in json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())["launches"]], [None])

    # -- the way from the program to the record --

    CHILD = """
import json, os, sys
launch, end = map(int, os.environ["M600_EVIDENCE"].split())
if sys.platform == "win32":
    import msvcrt
    end = msvcrt.open_osfhandle(end, os.O_WRONLY)
for row in json.loads(sys.argv[1]):
    os.write(end, json.dumps(row, sort_keys=True, separators=(",", ":")).encode() + b"\\n")
"""

    def test_a_real_program_hands_its_rows_over(self):
        """And one that hands over far more than the pipe holds, after the record is lost, is kept waiting by nobody."""
        for many in (1, 5_000):
            self.setUp()
            (self.folder / "evidence").mkdir()
            kept = private_record.Record(self.root, "run1.M1.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "u"}, {"identity": {}, "jumble": {}}, self.world)
            self.world.mkdir()
            self.assertEqual(kept.begin([])["state"], "began")
            line, job = kept.launch(), window.Job()
            stop = {"at": 1, "from": "host", "kind": "stop", "launch": 1, "lost": 0, "seq": 1}
            last = {"last": record.sha(canon(stop)), "rows": 1, "works": {"dispatch": 0, "job": 0}}
            rows = "[" + ",".join([json.dumps(stop)] * many + [json.dumps(last)]) + "]"
            code = self.CHILD.replace("json.loads(sys.argv[1])", f"({rows[1:-1]},)" if many == 1 else f"[{stop!r}] * {many}")
            if many > 1:
                kept.stream.size += 1  # as if somebody else had written to it
            process = job.start([sys.executable, "-c", code], env=dict(os.environ) | line.environment, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, **line.given)
            line.close()
            self.assertEqual(process.wait(300), 0)
            job.end()
            kept.exit(0)
            state = kept.close({"decisions": 0, "actions": 0})
            self.assertEqual(state["state"], "kept" if many == 1 else "lost", state)
            if many == 1:
                self.assertEqual(self.read(), 0)

    def test_copy_launch_in_private_record_and_no_text(self):
        """Part 1 never 1, 2, 3, 7: a copy launch stays apart from the solve, a crashed copy never looks whole, and no text/path enters."""
        self.setUp()
        (self.folder / "evidence").mkdir()
        kept = private_record.Record(self.root, "run1.M6.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "run1/M6/1"},
                                     {"identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
        self.world.mkdir()
        self.assertEqual(kept.begin([])["state"], "began")
        self.straight()
        line = kept.launch()
        copy_launch = (1 << 32) | 1
        main_copy = {"at": 1, "from": "host", "id": copy_launch, "kind": "copy", "launch": 1, "seq": 1}
        copy_open = {"at": 2, "epoch": 2, "from": "host", "genesis": "a" * 64, "kind": "opening", "launch": copy_launch, "opening": 1, "seq": 1}
        copy_close = {"at": 3, "from": "host", "kind": "closing", "launch": copy_launch, "opening": 1, "seq": 2}
        copy_stop = {"at": 4, "from": "host", "kind": "stop", "launch": copy_launch, "lost": 0, "seq": 3}
        copy_word = {"last": record.sha(canon(copy_stop)), "launch": copy_launch, "rows": 3, "works": {"dispatch": 0, "job": 0}}
        main_stop = {"at": 5, "from": "host", "kind": "stop", "launch": 1, "lost": 0, "seq": 2}
        main_word = {"last": record.sha(canon(main_stop)), "rows": 2, "works": {"dispatch": 0, "job": 0}}
        for item in (main_copy, copy_open, copy_close, copy_stop, copy_word, main_stop, main_word):
            line.write(canon(item) + b"\n")
        kept.exit(0)
        state = kept.close({"decisions": 0, "actions": 0})
        self.assertEqual(state["state"], "kept", kept.lost)
        ends = json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())
        self.assertEqual(ends["launches"][0]["copies"], [{"launch": copy_launch, "rows": 3, "last": copy_word["last"], "works": {"dispatch": 0, "job": 0}}])
        # Never 7: a text or path in a copy row or copy summary loses the record before writing.
        for bad in ({"at": 2, "from": "host", "kind": "closing", "launch": copy_launch, "opening": "C:\\Users\\Ada", "seq": 1},
                    {"last": "C:\\Users\\Ada", "launch": copy_launch, "rows": 1, "works": {"dispatch": 0, "job": 0}}):
            self.setUp()
            (self.folder / "evidence").mkdir()
            kept2 = private_record.Record(self.root, "run1.M6.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "run1/M6/1"},
                                          {"identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
            self.world.mkdir()
            kept2.begin([])
            line2 = kept2.launch()
            line2.write(canon(bad) + b"\n")
            self.assertTrue(kept2.lost)
            self.assertNotIn(b"Ada", (kept2.paths["stream"]).read_bytes())

    def test_pipe_held_by_stray_child_never_hangs_driver(self):
        """Part 1 never 4: a child that holds the pipe open cannot make the driver wait forever."""
        self.setUp()
        (self.folder / "evidence").mkdir()
        kept = private_record.Record(self.root, "run1.M6.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "run1/M6/1"},
                                     {"identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
        self.world.mkdir()
        kept.begin([])
        line = kept.launch()
        # Simulate a stray holder that refuses to close the write end, with a short timeout so the test is fast.
        dup = os.dup(line.end)
        try:
            with mock.patch.object(private_record, "WAIT", 0.1):
                t0 = time.monotonic()
                kept.exit(0)
                self.assertLess(time.monotonic() - t0, 5.0)
            self.assertIn("its line has not", kept.lost or "")
        finally:
            os.close(dup)

    def test_research_rows_in_private_record_and_no_text(self):
        """Part 2: private_record accepts research rows and research work count, and rejects text/path in them."""
        self.setUp()
        (self.folder / "evidence").mkdir()
        kept = private_record.Record(self.root, "run1.M9.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "run1/M9/1"},
                                     {"identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
        self.world.mkdir()
        self.assertEqual(kept.begin([])["state"], "began")
        self.straight()
        line = kept.launch()
        h = "a" * 64
        rows = [
            {"at": 1, "epoch": 0, "from": "host", "kind": "ropen", "launch": 1, "opening": 1, "seq": 1},
            {"at": 2, "command": h, "from": "host", "id": 1, "kind": "rbegin", "launch": 1, "opening": 1, "row": h, "seq": 2},
            {"at": 3, "actions": 42, "from": "host", "id": 1, "kind": "rfile", "launch": 1, "opening": 1, "order": 0, "seq": 3, "state": h},
            {"at": 4, "actions": 1, "fate": "completed", "from": "host", "id": 1, "kind": "rend", "last": h, "launch": 1, "opening": 1, "order": 1, "seq": 4, "state": h},
            {"at": 5, "actions": 0, "from": "host", "id": 1, "kind": "rread", "last": h, "launch": 1, "look": 0, "opening": 1, "order": 1, "row": h, "seq": 5, "state": h},
            {"at": 6, "command": h, "from": "host", "kind": "rrefused", "launch": 1, "opening": 1, "row": h, "seq": 6},
            {"at": 7, "from": "host", "kind": "rclose", "launch": 1, "opening": 1, "seq": 7},
            {"at": 8, "from": "host", "kind": "stop", "launch": 1, "lost": 0, "seq": 8},
        ]
        word = {"last": record.sha(canon(rows[-1])), "rows": 8, "works": {"dispatch": 0, "job": 0, "research": 1}}
        for item in (*rows, word):
            line.write(canon(item) + b"\n")
        kept.exit(0)
        state = kept.close({"decisions": 0, "actions": 0})
        self.assertEqual(state["state"], "kept", kept.lost)
        ends = json.loads((self.folder / "evidence" / "ends-1.json").read_bytes())
        self.assertEqual(ends["launches"][0]["works"]["research"], 1)
        # Text or path in a research row loses the record before writing.
        self.setUp()
        (self.folder / "evidence").mkdir()
        kept2 = private_record.Record(self.root, "run1.M9.1.evidence", self.folder / "evidence", {"build": "b", "fixture": "f", "unit": "run1/M9/1"},
                                      {"identity": fakes.FULL, "jumble": fakes.JUMBLE}, self.world)
        self.world.mkdir()
        kept2.begin([])
        line2 = kept2.launch()
        line2.write(canon({"at": 1, "command": "R01.json", "from": "host", "kind": "rrefused", "launch": 1, "opening": 1, "row": h, "seq": 1}) + b"\n")
        self.assertTrue(kept2.lost)
        self.assertNotIn(b"R01.json", kept2.paths["stream"].read_bytes())

    def test_a_window_with_a_record_starts_and_ends_each_launch_with_it(self):
        calls, api, ready = [], fakes.Windows(), self.folder / "ready.json"
        ready.write_text(json.dumps(fakes.READY), encoding="utf-8")
        line = mock.Mock(environment={"M600_EVIDENCE": "1 5"}, given={"pass_fds": (5,)}, close=lambda: calls.append("closed"))
        real = api.start

        def starts(*given):
            calls.append(given)
            api.exit = None
            return real(*given[:3])
        api.start = starts
        seat = window.Window(lambda: (["game.exe"], {"A": "b"}, self.folder, ready), api, self.clock)
        seat.record = mock.Mock(launch=lambda: calls.append("launch") or line, exit=lambda code: calls.append(("exit", code)))
        seat.open()
        api.exit = 0
        seat.open()
        api.exit = 7
        seat.close()
        seat.close()
        start = (["game.exe"], {"A": "b", "M600_EVIDENCE": "1 5"}, self.folder, {"pass_fds": (5,)})
        self.assertEqual(calls, ["launch", start, "closed", ("exit", 0), "launch", start, "closed", ("exit", 7)])
        calls.clear()  # no record starts the program as ever, and a lost one does not start it at all: nothing of it could be proved
        seat.record, api.exit = None, None
        seat.open()
        api.exit = 0
        seat.close()
        self.assertEqual(calls, [(["game.exe"], {"A": "b"}, self.folder)])
        seat.record = mock.Mock(launch=lambda: None)
        with self.assertRaises(Stop) as stopped:
            seat.open(lambda: calls.append("opening"))
        self.assertEqual((stopped.exception.reason, len(calls)), ("incomplete evidence", 1))
        api.start = mock.Mock(side_effect=OSError)  # a program that does not start leaves no open end
        seat.record = mock.Mock(launch=lambda: line)
        self.assertRaises(OSError, seat.open)
        self.assertEqual(calls[1:], ["closed"])


class Play(Case):
    """play.py: a unit from its file, on the fake Windows. The channel is one that plays turns on the port itself."""

    def setUp(self):
        Case.setUp(self)
        self.__dict__.pop("root", None)  # each unit has a folder of its own for its private record
        spend.Ledger().create()
        self.api, self.started, self.given, self.killed, self.places = fakes.Windows(), [], [], None, []
        self.api.pixels, self.logged = [Windows.drawn(1)], fakes.LOG.format(fakes.CARD)
        real = self.api.start

        def start(command, environment, folder, *given):
            self.given.append(given)
            self.started.append((command, environment, folder, sorted(path.relative_to(folder).as_posix() for path in folder.rglob("*") if path.is_file())))
            said = fakes.READY | {"build": environment["M600_BUILD_IDENTITY"]}
            (Path(environment["M600_EVENTS_DIR"]) / "ready.json").write_text(json.dumps(said), encoding="utf-8")
            (Path(environment["M600_EVENTS_DIR"]) / "godot.log").write_text(self.logged, encoding="utf-8")
            (Path(environment["M600_EVENTS_DIR"]) / "previews").write_bytes(b"")
            (folder / "session" / "layout").write_text("what the solver did", encoding="utf-8")
            self.api.exit = None
            return real(command, environment, folder)
        self.api.start = start

    def file(self, task=None, **more):
        """The file of a unit, its start state and its program. A unit of a formal run has a private record, if `record` is not None."""
        if task is None:
            if more.get("long") is True:
                task = "EJ"
                more = {"unit": "trial/EJ/1", "limits": {"decisions": 15, "actions": 80, "minutes": 15}} | more
            else:
                task = "M1"
        start_id = "EJ4" if task == "EJ" else task
        made, program, login = self.folder / "made", self.folder / "program", self.folder / "login"
        for folder in (made / start_id / "session", program, login):
            folder.mkdir(parents=True, exist_ok=True)
        (made / start_id / "session" / "journal").write_bytes(b"")
        if task == "M6":
            (made / task / "practice").mkdir(exist_ok=True)
            (made / task / "practice" / "fixture.json").write_text("{}")
        if not (program / "game.exe").exists():
            fakes.product(program)
        (made / f"{start_id}.json").write_text(json.dumps(start(task) | {
            "task": start_id, "files_digest": fixtures.digest(made / start_id), "state_digest": "d"}))
        (self.folder / "private.txt").write_text(SECRET, encoding="utf-8")
        config = {"unit": f"run1/{task}/1", "channel": "subscription", "long": False, "start": str(made), "world": str(self.world),
                  "program": str(program), "command": ["{program}/game.exe", "--log-file", "{events}/godot.log"],
                  "environment": {"M600_CHROME": "1"}, "safe": True, "ready": {name: start()["ready"][name] for name in ("session", "services")}, "private": str(self.folder / "private.txt"), "client": ["claude.exe"], "login": str(login)} | more
        config |= self.option() if config["unit"].partition("/")[0] in spend.FORMAL and "record" not in config else {}
        config = {name: value for name, value in config.items() if value is not None}
        path = self.folder / "unit.json"
        path.write_text(json.dumps(config), encoding="utf-8")
        run = config["unit"].partition("/")[0]
        if spend.LEDGER.exists() and run in ("run1", "trial") and not spend.Ledger().marked(f"{run}.program")[0]:
            play.seal(run, program, self.api)
        return path

    def plays(self, path, *turns, entry=(finish("I looked around."),), rest=bool, ask=None, prove=None):
        """Plays the file. The test's own folder may name a person, and a person's folders lie above it: only the listed text is looked
        for, and only inside of the test's folder."""
        self.said, beside = [], surroundings.beside

        def played(unit, *given):
            self.places.append(given[2])
            part = "task" if unit.task["brief"] else "entry"
            if self.killed == "before the " + part:
                raise Died

            def talk():
                self.said.append((part, unit.prompt, unit.begin()))
                for turn in turns if unit.task["brief"] else entry:
                    if self.killed == part:
                        raise Died
                    self.answer(unit, turn() if callable(turn) else turn)
            return unit.played(talk, ask)
        with mock.patch.object(surroundings, "private", lambda path: path.read_text(encoding="utf-8").splitlines()), \
                mock.patch.object(surroundings, "beside", lambda folder: [one for one in beside(folder) if str(self.folder) in one]), \
                mock.patch.object(serve, "prove", lambda *given, single: (prove or (lambda *_: []))(*given)), mock.patch.object(serve, "play", played):
            return play.play(path, rest, self.api, self.clock)

    def sealed(self, run="run1"):
        return json.loads((spend.LEDGER.with_name("programs") / f"{run}.json").read_bytes())

    def log(self, part, *kinds):
        folder = self.folder / part
        return [row for row in record.read(folder)[0] if not kinds or row["kind"] in kinds]

    def test_a_unit_from_its_file(self):
        result = self.plays(self.file(), act(press("U")), finish(), entry=[act(press("R")), finish()])
        self.assertEqual((result["reason"], result["class"], result["entry"]["reason"], result["entry"]["class"]), ("finish", "finished", "finish", "finished"))
        self.assertEqual([part for part, *_ in self.said], ["entry", "task"])
        self.assertIn("Nobody has given you a task", self.said[0][1])
        self.assertNotIn(TASK["M1"]["brief"], self.said[0][1])
        self.assertIn(TASK["M1"]["brief"], self.said[1][1])
        places = [self.folder / "world-entry-1", self.world]
        for (command, environment, folder, files), place in zip(self.started, places, strict=True):
            self.assertEqual((command, folder), ([f"{self.folder / 'program'}/game.exe", "--log-file", f"{place / 'events' / '1'}/godot.log"], place))
            self.assertRegex(environment.pop("M600_EVIDENCE"), r"^1 \d+$")
            self.assertEqual({name: value for name, value in environment.items() if name.startswith("M600_")}, {
                "M600_CHROME": "1", "M600_UNIT": "1", "M600_EVENTS_DIR": str(place / "events" / "1"), "M600_SESSION_DIR": str(place / "session"),
                "M600_OVERLAY_DIR": str(place / "overlay"), "M600_SAFE_MODE": "1", "M600_BUILD_IDENTITY": self.sealed()["facts"]["build"]})
            self.assertEqual(environment["M600_EVENTS_DIR"], str(place / "events" / "1"))
            self.assertEqual(environment["M600_UNIT"], "1", "without it the program never says that it is ready")
            self.assertNotIn("USERNAME", environment)
            self.assertEqual(files, ["session/journal"])  # the task begins with the start state, whatever was done in the entry
        self.assertIn("events/1/ready.json", self.log("evidence", "sealed")[0]["files"])
        for part, head in (("evidence", result["head"]), ("entry-1", result["entry"]["head"])):
            rows, _, _ = record.read(self.folder / part, head)
            self.assertEqual(spend.Ledger().marked(f"run1.M1.1.{part}"), [len(rows), head])  # the ledger holds the last row of each
        with self.assertRaisesRegex(Stop, "the unit has ended"):
            self.plays(self.file(), finish())

    def test_a_long_unit_goes_on_with_a_file_whose_path_grows_too_long(self):
        path, rest, name = self.file(long=True), iter([False, True]), self.deep(self.world)

        def rested():
            if now := next(rest):
                (self.world / name).parent.mkdir(parents=True)
                (self.world / name).write_bytes(b"a shader that the engine keeps")
            return now
        self.assertEqual(self.plays(path, act(press("U")), rest=rested)["class"], "paused")
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        copy = self.folder / "world-entry-2" / name
        self.assertGreater(len(str(copy)), 260)
        self.assertEqual(surroundings.far(copy).read_bytes(), b"a shader that the engine keeps")

    def test_a_long_unit_goes_on_from_its_file_after_another_entry(self):
        path, rest = self.file(long=True), iter([False, False, True])
        result = self.plays(path, act(press("U")), ["note", {"text": "First U."}], rest=lambda: next(rest))
        self.assertEqual((result["class"], result["entry"]["class"]), ("paused", "finished"))
        self.assertNotIn("Your last note", self.said[0][2][1])
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.assertEqual([(folder.name, Path(environment["M600_EVENTS_DIR"]).name) for _, environment, folder, _ in self.started],
                         [("world-entry-1", "1"), ("world", "1"), ("world-entry-2", "2"), ("world", "2")])
        self.assertIn("session/layout", self.started[2][3])  # a copy of what the solver left
        for part, _, message in self.said:
            self.assertIn("Your last note to yourself: First U.", message[1], part)
        self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path)

    def test_no_reply_in_a_long_units_entry_or_trial_waits_for_a_new_start(self):
        path = self.file(long=True)

        def exhausted(*_):
            raise Stop("no reply", "quota")
        for options in ({"prove": exhausted}, {"entry": [exhausted]}):
            result = self.plays(path, finish(), **options)
            self.assertEqual((result["reason"], result["class"]), ("no reply", "paused"))
            self.assertFalse(self.log("evidence"))
        self.assertEqual(self.plays(path, finish())["reason"], "finish")

    def test_the_moments_of_the_entry_are_not_asked_about_again(self):
        turn = [act({"do": "press", "key": "U", "with": []}), act(click(5_000, 0)), finish()]
        self.plays(self.file(), *turn, entry=turn, ask=Feel.solver(fakes.REPORT))
        self.assertEqual([row["moment"] for row in self.log("entry-1", "answer")], ["the first surprise", "the entry"])
        self.assertEqual([row["moment"] for row in self.log("evidence", "answer")], ["the task", "the end"])
        self.assertEqual([row["text"] for row in self.log("evidence", "answer")], ["It was fine.", fakes.REPORT])
        self.assertEqual(self.log("entry-1", "report"), [])  # the entry has notes and no report
        said = json.dumps([message[1:] for _, _, message in self.said]) + json.dumps([row["text"] for row in self.log("evidence", "told")])
        self.assertNotIn("It was fine.", said)  # no answer enters what the solver is told later

    def test_r4_18_only_the_sealed_program_is_started(self):
        program = self.folder / "program"

        def change():
            (program / "game.exe").write_bytes(b"y")  # of the same size

        def add():
            (program / "data").mkdir()
            (program / "data" / "more.pck").write_bytes(b"")

        def lose():
            (program / "game.exe").rename(self.folder / "away.exe")
            (program / "other.exe").write_bytes(b"x")
        for spoil, first in ((change, "1, the first is game.exe"), (add, "1, the first is data/more.pck"), (lose, "2, the first is game.exe")):
            with self.subTest(spoil.__name__):
                self.setUp()
                program = self.folder / "program"
                path = self.file()
                spoil()
                with self.assertRaisesRegex(Stop, first) as raised:
                    self.plays(path, finish())
                self.assertEqual((raised.exception.reason, raised.exception.stops_run, self.started, self.world.exists()), ("wrong identity", True, [], False))
                self.setUp()  # and in the entry: the task gets its end, and does not begin
                program = self.folder / "program"
                path = self.file()

                def spoils():
                    spoil()
                    return finish()
                result = self.plays(path, finish(), entry=[spoils])
                self.assertEqual((result["reason"], result["stops_run"], result["also"], len(self.started)),
                                 ("wrong identity", True, [["finish", "I see one turn."]], 1))
                self.assertEqual([row["reason"] for row in self.log("entry-1", "result")], ["wrong identity"])
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_r5_2_a_change_in_the_last_unit_is_seen(self):
        for killed in (False, True):
            with self.subTest(killed=killed):
                self.setUp()
                path = self.file()

                def spoils():
                    (self.folder / "program" / "game.exe").write_bytes(b"y")
                    if killed:
                        raise Died
                    return finish()
                if killed:
                    self.assertRaises(Died, self.plays, path, spoils)
                    result = self.plays(path)
                    self.assertEqual(result["also"][0][0], "wrong identity")
                else:
                    result = self.plays(path, spoils)
                    self.assertEqual((result["reason"], result["also"]), ("wrong identity", [["finish", "I see one turn."]]))
                self.assertTrue(result["stops_run"])
                self.assertIn("wrong identity", json.dumps(self.log("evidence", "result")))

    def test_r5_3_a_link_and_an_emptied_folder_stop_the_run(self):
        def link():
            (self.folder / "outside").mkdir()
            if sys.platform == "win32":
                import _winapi
                _winapi.CreateJunction(str(self.folder / "outside"), str(self.folder / "program" / "data"))
                self.addCleanup(os.rmdir, self.folder / "program" / "data")
            else:
                (self.folder / "program" / "data").symlink_to(self.folder / "outside")

        def lose():
            shutil.rmtree(self.folder / "program")

        def empty():
            lose()
            (self.folder / "program").mkdir()
        for spoil, words in ((link, "data in the program's folder is a link"), (empty, "holds no file"), (lose, "holds no file")):
            with self.subTest(spoil.__name__):
                self.setUp()
                path = self.file()
                spoil()
                with self.assertRaisesRegex(Stop, words) as raised:
                    self.plays(path, finish())
                self.assertEqual((raised.exception.reason, raised.exception.stops_run), ("wrong identity", True))

    def test_r4_18_a_program_is_sealed_once_and_every_unit_names_the_list(self):
        path = self.file()
        listed = spend.LEDGER.with_name("programs") / "run1.json"
        digest = record.sha(listed.read_bytes())
        self.assertEqual((self.sealed()["format"], self.sealed()["run"], self.sealed()["formal"]), (play.SEAL, "run1", True))
        self.assertEqual(self.sealed()["files"], surroundings.contents(self.folder / "program"))
        self.assertRaisesRegex(Stop, "sealed already", play.seal, "run1", self.folder / "program", self.api)
        self.assertRaisesRegex(Stop, "nobody has sealed", self.plays, self.file(unit="run2/M1/1"), finish())
        self.assertEqual(self.plays(self.file(), finish())["reason"], "finish")
        for part in ("entry-1", "evidence"):
            self.assertEqual(self.log(part, "began")[0]["pins"]["program"], digest)
        self.assertEqual(spend.Ledger().marked("run1.program"), [1, digest])
        self.assertRaisesRegex(Stop, "nobody has sealed", self.plays, self.file("ES", unit="run1b/ES/1", long=True), finish())  # run 1's seal is not its part's
        self.assertRaisesRegex(Stop, "long units only", self.plays, self.file(unit="run1b/M1/1"), finish())
        for bad in ("Run 1", "run1/M1", "", "run", "run3", "run-1", "run01", "run1c"):  # the formal ones are run1, its later part and run2
            self.assertRaisesRegex(Stop, "no name of a run", play.seal, bad, self.folder / "program", self.api)
        other = self.folder / "empty"
        other.mkdir()
        self.assertRaisesRegex(Stop, "holds no file", play.seal, "trial", other, self.api)
        fakes.product(other)
        self.assertEqual(play.seal("trial", other, self.api)["formal"], False)  # what was refused can be done again
        # Nobody puts another list in its place, alone or together with its mark.
        (self.folder / "program" / "game.exe").write_bytes(b"y")
        listed.write_text(json.dumps(self.sealed() | {"files": surroundings.contents(self.folder / "program")}))
        self.assertRaisesRegex(Stop, "not the one that was sealed", play.sealed, "run1", self.folder / "program")
        mark = spend.LEDGER.with_name("units") / "run1.program.json"
        for rows in (1, 2):
            mark.write_text(json.dumps({"rows": rows, "head": record.sha(listed.read_bytes())}))
            self.assertRaises((spend.Damaged, Stop), self.plays, path, finish())
        mark.unlink()
        self.assertRaises(spend.Damaged, play.seal, "run1", self.folder / "program", self.api)

    def test_the_program_of_one_run_plays_no_unit_of_another(self):
        """Its units would draw on the other run's share."""
        self.file()
        program = self.folder / "program"
        self.assertRaisesRegex(Stop, "belongs to run1", play.seal, "run2", program, self.api)
        self.assertRaisesRegex(Stop, "belongs to run1", play.seal, "trial", program, self.api)
        second = self.folder / "second"
        fakes.product(second)
        play.seal("run2", second, self.api)
        self.assertRaisesRegex(Stop, "wrong identity", self.plays, self.file(unit="run2/M1/1"), finish())
        for name in ("programs/run2.json", "units/run2.program.json"):  # and run1's list under run2's name is no seal of it
            shutil.copy(spend.LEDGER.with_name(name.split("/")[0]) / name.split("/")[1].replace("run2", "run1"), spend.LEDGER.parent / name)
        self.assertRaises((Stop, spend.Damaged), self.plays, self.file(unit="run2/M1/1"), finish())
        for bad in ("run3/M1/1", "run-1/M1/1", "run/M1/1"):
            self.assertRaisesRegex(Stop, "no name of a run", self.plays, self.file(unit=bad), finish())
        self.assertEqual(self.started, [])

    def test_the_seal_holds_what_the_program_is(self):
        self.file()
        listed, kernel = self.sealed(), facts.KERNEL / "src"
        found = listed["facts"]
        self.assertEqual((found["identity"], found["jumble"], found["overlay"]), (fakes.FULL, fakes.JUMBLE, None))
        self.assertRegex(found["build"], "^c9-product-[0-9a-f]{16}$")
        self.assertRegex(found["kernel"], "^c600-kernel [0-9.]+ sources-sha256:[0-9a-f]{64}$")
        self.assertEqual(found["tables"], {name: record.sha((ROOT / place).read_bytes()) for name, place in facts.TABLES.items()})
        self.assertEqual((listed["card"], listed["screen"]), (fakes.CARD, fakes.SCREEN))
        self.assertTrue(kernel.is_dir())
        table = (ROOT / facts.TABLES["commands"]).read_bytes()
        for name, change in (("another kernel", b"pub fn build"), ("another table", table)):  # built from other sources than these
            other = self.folder / name
            fakes.product(other)
            library = other / "build" / facts.build_product.HOST_DLL
            self.assertIn(change, library.read_bytes())
            library.write_bytes(library.read_bytes().replace(change, b"x"))
            with self.assertRaisesRegex(Stop, f"wrong identity.*{name}"):
                play.seal("trial", other, self.api)
        shutil.copytree(self.folder / "program" / "build", self.folder / "program" / "older")
        self.assertRaisesRegex(Stop, "one product build", facts.read, self.folder / "program")

    def test_another_build_kernel_card_screen_or_overlay_stops_the_run_before_a_picture(self):
        def card():
            self.logged = fakes.LOG.format("Card 2")

        def screen():  # it changed between the look before the unit and the start of the program
            real = self.api.screen
            self.api.screen = lambda handle=None: real(handle) | ({"dpi": 144} if handle else {})

        def silent():
            self.logged = "Godot Engine v4\n"

        def overlay():  # the program could not use the run's overlay and laid it aside
            real = self.api.start

            def start(command, environment, folder, *given):
                (Path(environment["M600_OVERLAY_DIR"]) / "overlay.set-aside-1.json").write_text("{}")
                return real(command, environment, folder, *given)
            self.api.start = start
        for change, reason, named in ((card, "wrong identity", "card"), (screen, "wrong identity", "screen"), (silent, "incomplete evidence", "card"),
                                      (overlay, "wrong identity", "overlay")):
            with self.subTest(change.__name__):
                self.setUp()
                fakes.product(self.folder / "program")
                (self.folder / "program" / "overlay").mkdir()
                (self.folder / "program" / "overlay" / "overlay.json").write_text("{}")
                path = self.file(safe=False)
                change()
                result = self.plays(path, finish())
                self.assertEqual((result["reason"], result["entry"]["reason"] if "entry" in result else None), (reason, None) if reason == "wrong identity" else (reason, reason))
                self.assertIn(named, result["note"])
                self.assertEqual((self.log("entry-1", "seen"), self.log("entry-1", "told"), self.said), ([], [], []))
        self.setUp()
        path = self.file()
        self.api.shows = self.api.shows | {"hertz": 120}  # a laptop changes that by itself, as it goes from mains to its battery
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.assertEqual(self.log("evidence", "opened")[0]["facts"], {"card": fakes.CARD, "screen": fakes.SCREEN | {"hertz": 120}, "overlay": "safe mode",
                                                                      "customised": None})
        with mock.patch.dict(facts.TABLES, {"commands": facts.TABLES["policy"]}):  # the checkout has other tables or another kernel than at the seal
            self.assertRaisesRegex(Stop, "wrong identity", play.sealed, "run1", self.folder / "program")

    def test_a_later_start_names_the_customisations_that_it_ran_with(self):
        """What the seal says of the run's customisations holds for the first start alone: the solver may change them and come back."""
        fakes.product(self.folder / "program")
        (self.folder / "program" / "overlay").mkdir()
        (self.folder / "program" / "overlay" / "overlay.json").write_text("the named one")
        real, sends, starts = self.api.start, self.api.send, []

        def send(event):  # the program ends as soon as the solver closes it
            done = sends(event)
            self.api.exit = 0 if event == ("key", "F4", False) else self.api.exit
            return done

        def start(command, environment, folder, *given):
            starts.append(record.sha((Path(environment["M600_OVERLAY_DIR"]) / "overlay.json").read_bytes()))
            return real(command, environment, folder, *given)

        def changed():
            (self.world / "overlay" / "overlay.json").write_text("the solver's own")
            return act(CLOSE)
        self.api.start, self.api.send = start, send
        self.plays(self.file(task="M4", safe=False), changed, finish())
        found = [row["facts"]["customised"] for part in ("entry-1", "evidence") for row in self.log(part, "opened")]
        self.assertEqual((found, len(set(found)) > 1), (starts, True))

    def test_the_program_gets_the_runs_overlay_or_none(self):
        fakes.product(self.folder / "program")
        (self.folder / "program" / "overlay").mkdir()
        (self.folder / "program" / "overlay" / "overlay.json").write_text("the named one")
        self.assertEqual(self.plays(self.file(safe=False), finish())["reason"], "finish")
        for _, environment, folder, files in self.started:
            self.assertNotIn("M600_SAFE_MODE", environment)
            self.assertIn("overlay/overlay.json", files)
        self.assertEqual(self.log("evidence", "opened")[0]["facts"]["overlay"], self.sealed()["facts"]["overlay"])
        self.assertEqual(self.log("evidence", "opened")[0]["facts"]["customised"], record.sha(b"the named one"))
        self.setUp()
        self.assertRaisesRegex(Stop, "no overlay", self.plays, self.file(safe=False), finish())
        self.assertEqual(self.started, [])

    def test_a_start_state_of_another_model_is_not_played(self):
        path = self.file()
        journal = self.folder / "made" / "M1" / "session" / "journal"
        journal.write_bytes(fakes.frame(record="command_session", identity=fakes.FULL | {"model_id": "other"}, session="s", start="0"))
        (self.folder / "made" / "M1.json").write_text(json.dumps(start() | {"task": "M1", "files_digest": fixtures.digest(journal.parents[1]), "state_digest": "d"}))
        self.assertRaisesRegex(Stop, "another model", self.plays, path, finish())
        self.assertEqual((self.started, self.world.exists()), ([], False))

    def test_the_folder_files_reaches_the_program(self):
        """The window opens the folder `files` that lies beside its session's (tools/looklab/tests/K2UnitTests.cs)."""
        path = self.file("M9")
        made = self.folder / "made" / "M9"
        (made / "files").mkdir()
        (made / "files" / "claim.json").write_text("{}")
        (self.folder / "made" / "M9.json").write_text(json.dumps(start("M9") | {"task": "M9", "files_digest": fixtures.digest(made), "state_digest": "d"}))
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        for _, environment, folder, files in self.started:
            self.assertIn("files/claim.json", files)
            self.assertEqual(Path(environment["M600_SESSION_DIR"]).parent / "files", folder / "files")

    def test_a_formal_run_tells_that_no_imported_macro_counts(self):
        words = check.marked(driver.MESSAGES, "formal")
        self.assertEqual(self.plays(self.file(), finish())["reason"], "finish")
        self.assertEqual([words in prompt for _, prompt, _ in self.said], [False, True])
        self.setUp()
        other = self.folder / "program"
        fakes.product(other)
        play.seal("trial", other, self.api)
        with mock.patch.object(play, "seal"):
            path = self.file(unit="trial/M1/1")
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.assertEqual([words in prompt for _, prompt, _ in self.said], [False, False])

    def test_a_unit_with_an_imported_macro_is_not_passed(self):
        def said(*rows, **more):
            path = self.folder / "out.json"
            entries = [{"kind": "epoch"}, *({"number": n, "row": row, "import": mark, "target": at[0] if at else None} for n, (row, mark, *at) in enumerate(rows, 1))]
            path.write_text(json.dumps({"exit": 0, "actions": len(rows), "entries": entries} | more))
            return private_record.imported([path])
        # M10 takes up a log, which is no macro, takes it back and puts it back.
        clean = [("twist.apply", None), ("file.log.import", "whole"), ("operation.execute", None), ("session.undo", "parts", 2), ("session.redo", "parts", 2)]
        self.assertEqual(said(*clean), [])
        for mark in ("whole", "parts"):
            self.assertEqual(said(*clean, ("operation.execute", mark)), ["out.json, action 6: operation.execute"])
        self.assertEqual(said(("file.macro.import", "whole"), ("session.undo", "parts", 1)),
                         ["out.json, action 1: file.macro.import", "out.json, action 2: session.undo"])
        for bad in ({"actions": 1, "entries": [{"number": 1, "row": "twist.apply"}]}, {"actions": 1}, {"actions": 1, "entries": None}, {"exit": 4},
                    {"actions": 1, "entries": [{"number": 1, "row": "twist.apply", "import": "some"}]}):
            self.assertRaises(Stop, said, **bad)  # what does not say it proves nothing
        self.assertRaises(Stop, private_record.imported, [])
        said(*clean, ("operation.execute", "whole"))
        with mock.patch("builtins.print") as printed:
            self.assertEqual(play.main(["imported", str(self.folder / "out.json")]), 1)
        self.assertIn("action 6", printed.call_args[0][0])
        said(*clean)
        with mock.patch("builtins.print"):
            self.assertEqual(play.main(["imported", str(self.folder / "out.json")]), 0)

    def test_r4_18_a_seal_that_was_cut_off_is_none(self):
        self.file(unit="run2/M1/1")
        shutil.rmtree(self.folder / "program")
        fakes.product(self.folder / "program")
        real = spend.replaced
        for name in ("run2.json", "run2.program.json"):  # it dies before the list is there, and before the mark is
            def dies(path, value, name=name):
                if path.name == name:
                    raise Died
                return real(path, value)
            with mock.patch.object(spend, "replaced", dies):
                self.assertRaises(Died, play.seal, "run2", self.folder / "program", self.api)
            self.assertRaisesRegex(Stop, "nobody has sealed", play.sealed, "run2", self.folder / "program")
        with mock.patch.object(spend.Ledger, "_append", side_effect=Died):  # and here before the ledger has it: the next one takes it up
            self.assertRaises(Died, play.seal, "run2", self.folder / "program", self.api)
        self.assertRaisesRegex(Stop, "sealed already", play.seal, "run2", self.folder / "program", self.api)
        self.assertRegex(play.sealed("run2", self.folder / "program"), "^[0-9a-f]{64}$")

    def test_r4_18_no_link_leads_out_of_the_program(self):
        if sys.platform != "win32":
            self.skipTest("a junction is a thing of Windows")
        import _winapi
        self.file()
        (self.folder / "outside").mkdir()
        _winapi.CreateJunction(str(self.folder / "outside"), str(self.folder / "program" / "data"))
        self.addCleanup(os.rmdir, self.folder / "program" / "data")
        self.assertRaisesRegex(Stop, "data in the program's folder is a link", play.sealed, "run1", self.folder / "program")

    def test_r4_05_one_driver_plays_at_a_time(self):
        path, found = self.file(), []

        def second():
            try:
                play.play(path)
            except spend.Refused as error:
                found.append(str(error))
            return finish()
        self.plays(path, second, entry=[second])
        self.assertEqual(found, ["another process holds the driver"] * 2)
        self.assertEqual(len(self.log("evidence", "began")), 1)

    def test_r4_04_a_unit_whose_driver_died_has_one_end(self):
        for killed, long in itertools.product(("before the entry", "entry", "before the task", "task"), (False, True)):
            with self.subTest(killed, long=long):
                self.setUp()
                path, self.killed = self.file(long=long), killed
                self.assertRaises(Died, self.plays, path, act(press("U")), finish())
                self.killed, starts = None, len(self.started)
                if long:  # it goes on, after another entry
                    self.assertEqual(self.plays(path, finish())["reason"], "finish")
                elif killed == "before the entry":  # nothing of it had begun
                    self.assertEqual((self.plays(path, finish())["reason"], self.started[0][3]), ("finish", ["session/journal"]))
                else:
                    result = self.plays(path, finish())
                    self.assertEqual((result["reason"], result["stops_run"], len(self.started)), ("driver died", True, starts))
                    self.assertEqual([row["reason"] for row in self.log("evidence", "result")], ["driver died"])
                if killed == "entry":
                    self.assertEqual([row["reason"] for row in self.log("entry-1", "result")], ["driver died"])
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())
                self.assertEqual(len(self.log("evidence", "result")), 1)

    def proves(self):
        """Counts the clients that are proven, and so started."""
        self.clients = []
        return lambda *given: self.clients.append(given) or []

    def test_k2_r1_03_a_stop_in_an_entry_is_not_lost_with_the_driver(self):
        """An entry that had ended for something which stops the run, and whose driver died at each step after that."""
        for reason in sorted(RUN_STOPS - {"interrupted", "driver died"}):
            for last in ("end", "closed", "sealed"):
                with self.subTest(reason, last=last):
                    self.setUp()
                    path, real = self.file(long=True), record.Evidence.put

                    def put(kept, kind, **fields):
                        head = real(kept, kind, **fields)
                        if self.killed is None and kind == last:
                            self.killed = last
                        if self.killed:
                            raise Died
                        return head

                    def stops():
                        raise Stop(reason)
                    with mock.patch.object(record.Evidence, "put", put):
                        self.assertRaises(Died, self.plays, path, finish(), entry=[stops])
                    self.killed, starts = None, len(self.started)
                    if reason not in driver.OVER:  # a pause of the unit, which plays another entry
                        self.assertEqual(self.plays(path, finish())["reason"], "finish")
                        continue
                    result = self.plays(path, finish(), prove=self.proves())
                    self.assertEqual((result["reason"], result["stops_run"]), (reason, True))
                    self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish(), prove=self.proves())
                    self.assertEqual((len(self.started), self.clients, (self.folder / "evidence" / "log-1.jsonl").exists()), (starts, [], False))

    def test_k2_r1_04_a_formal_unit_always_records(self):
        with self.assertRaisesRegex(Stop, "a unit of a formal run has a private record"):
            self.plays(self.file(record=None), finish())
        self.assertEqual((self.started, self.world.exists()), ([], False))

    def test_k2_r1_04_no_client_starts_beside_a_record_that_is_gone(self):
        """That of the task, and that of an entry before it; or the file asks for none any more."""
        for part in ("evidence", "entry-1", None):
            with self.subTest(part):
                self.setUp()
                path, rest = self.file(long=True, **self.option()), iter([False, True])
                self.assertEqual(self.plays(path, act(press("U")), rest=lambda: next(rest))["class"], "paused")
                starts = len(self.started)
                if part:
                    next(self.root.glob(f"trial.EJ.1.{part}-1-*/choices.jsonl")).unlink()
                else:
                    path = self.file(long=True)
                result = self.plays(path, finish(), prove=self.proves())
                self.assertEqual((result["reason"], result["class"], result["stops_run"]), ("incomplete evidence", "infrastructure", False))
                self.assertEqual((len(self.started), self.clients, (self.folder / "entry-2").exists()), (starts, [], False))
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_k2_r1_08_a_death_while_a_world_is_copied_strands_nothing(self):
        """Right after each folder and each copy that the driver makes for an entry, at the first start and when a long unit goes on: the next
        driver plays the unit to its end, in whole copies, and what was there before is as it was."""
        def files(folder):
            return {path.relative_to(folder).as_posix(): path.read_bytes() for path in folder.rglob("*") if path.is_file()}
        for paused in (False, True):
            steps = 0
            for step in itertools.count(1):
                self.setUp()
                path, rest = self.file(long=True, **self.option()), iter([False, True])
                if paused:
                    self.assertEqual(self.plays(path, act(press("U")), rest=lambda: next(rest))["class"], "paused")
                kept = {name: files(self.folder / name) for name in ("world", "evidence", "entry-1", "world-entry-1") if paused}
                count, starts, dead = itertools.count(1), len(self.started), []

                def mortal(real, at):
                    def call(*given, **more):
                        if dead:
                            raise Died
                        answer, name = real(*given, **more), Path(str(given[at]).removeprefix("\\\\?\\")).relative_to(self.folder).as_posix()
                        if re.fullmatch(r"(entry-\d|world(-entry-\d)?)(/session|/temp)?", name) and next(count) == step:
                            dead.append(name)
                            raise Died
                        return answer
                    return call
                self.killed = "before the entry"
                with mock.patch.object(shutil, "copytree", mortal(shutil.copytree, 1)), mock.patch.object(os, "mkdir", mortal(os.mkdir, 0)), \
                        mock.patch.object(surroundings, "stamp", mortal(surroundings.stamp, 0)):
                    self.assertRaises(Died, self.plays, path, finish())
                self.killed = None
                if not dead:
                    break
                steps += 1
                for name, was in kept.items():
                    self.assertEqual(files(self.folder / name), was, name)
                result = self.plays(path, act(press("R")), finish(), entry=[act(press("F")), finish()])
                self.assertEqual((result["reason"], result["used"]["decisions"]), ("finish", 3 if paused else 2), step)
                entry, task = self.started[starts:]
                self.assertEqual((entry[2].name.startswith("world-entry-"), task[2]), (True, self.world))
                if not paused:
                    self.assertEqual((entry[3], task[3]), (["session/journal"], ["session/journal"]), step)
                else:
                    self.assertLessEqual({name for name in kept["world"]}, set(entry[3]), step)
            self.assertGreater(steps, 5 if paused else 15)

    def test_k2_r1_08_a_world_that_a_former_driver_left_without_evidence_is_passed_over(self):
        path, rest = self.file(long=True), iter([False, True])
        self.plays(path, act(press("U")), rest=lambda: next(rest))
        shutil.copytree(self.world, self.folder / "world-entry-2")
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.assertEqual([folder.name for _, _, folder, _ in self.started], ["world-entry-1", "world", "world-entry-3", "world"])

    def test_k2_r1_08_a_folder_that_was_not_empty_is_nobodys_world(self):
        self.world.mkdir()
        (self.world / "somebody's").write_text("x")
        for _ in range(2):
            self.assertRaisesRegex(Stop, "the world is not empty", self.plays, self.file(long=True), finish())
        self.assertEqual((self.started, (self.folder / "entry-1").exists()), ([], False))

    def test_r4_05_evidence_that_is_lost_is_missed(self):
        path = self.file()
        self.killed = "task"
        self.assertRaises(Died, self.plays, path, finish())
        spend.Ledger().carry()
        self.killed = None
        for name in ("evidence", "entry-1"):
            (self.folder / name).rename(self.folder / "away")
            self.assertRaises(record.Damaged, self.plays, path, finish())
            for folder in (self.folder / name / "frames", self.folder / name):
                folder.rmdir()
            (self.folder / "away").rename(self.folder / name)
        mark = spend.LEDGER.with_name("units") / "run1.M1.1.evidence.json"
        mark.rename(self.folder / "away")
        self.assertRaises(spend.Damaged, self.plays, path, finish())

    def test_an_entry_ends_the_unit_only_if_it_stops_the_run(self):
        for reason, long, goes_on in (("crash", False, True), ("no reply", False, True), ("keys still down", False, False), ("budget refused", True, False),
                                      ("interrupted", False, False), ("interrupted", True, False)):
            with self.subTest(reason, long=long):
                self.setUp()
                path = self.file(long=long)

                def stops():
                    raise Stop(reason)
                result = self.plays(path, finish(), entry=[stops])
                self.assertEqual((self.folder / "evidence" / "log-1.jsonl").exists(), goes_on)
                self.assertEqual(result["reason"], "finish" if goes_on else reason)
                if long:  # it can go on, and for a refused budget a person is told
                    self.assertEqual((result["class"], result["stops_run"]), ("paused", reason != "interrupted"))
                    self.assertEqual(self.plays(path, finish())["reason"], "finish")
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_r4_06_a_private_text_in_a_unit_is_found_before_anything_is_shown(self):
        for more in ({"command": ["{program}/game.exe", play.LOG, SECRET]}, {"environment": {"WHO": SECRET}}, None):
            self.setUp()
            more = more or {"environment": {"WHERE": str(self.folder / "made" / "M1")}}  # the start state, and not the unit's copy
            result = self.plays(self.file(**more), finish())
            self.assertEqual((result["reason"], result["stops_run"], self.log("entry-1", "told", "seen"), self.started), ("private text in reach", True, [], []))
            self.assertNotIn(SECRET, (self.folder / "entry-1" / "log-1.jsonl").read_text())
        self.setUp()  # in the record beside the start state, whose own files are as they were
        path = self.file("M5")
        state = json.loads((self.folder / "made" / "M5.json").read_text())
        state["named"]["Q"] = f"the piece of {SECRET}"
        (self.folder / "made" / "M5.json").write_text(json.dumps(state))
        result = self.plays(path, finish())
        self.assertEqual((result["reason"], self.said, self.started), ("private text in reach", [], []))
        self.setUp()  # and one that the program writes during an action

        def writes():
            (self.world / "session" / "history").write_text(SECRET, encoding="utf-8")
            return act(press("U"))
        result = self.plays(self.file(), writes, finish())
        self.assertEqual((result["reason"], result["stops_run"], len(self.log("evidence", "seen"))), ("private text in reach", True, 1))

    def test_r4_07_nothing_begins_before_the_client_is_proven(self):
        def prove(*given):
            self.assertEqual([tool["name"] for tool in given[-1]], ["act", "finish"])
            self.assertFalse(self.world.exists() or (self.folder / "entry-1").exists())
            raise Stop("channel failure", "not alone")
        path = self.file()
        self.assertRaisesRegex(Stop, "not alone", self.plays, path, finish(), prove=prove)
        self.assertEqual((self.started, self.world.exists()), ([], False))
        self.assertEqual(self.plays(path, finish())["reason"], "finish")  # it never began, so it can be played

    def test_r5_4_the_client_works_where_nothing_names_a_person(self):
        found, place = [], self.folder / "world-client-1"

        def prove(command, environment, folder, tools):
            found.append((environment, folder, sorted(one.relative_to(folder).as_posix() for one in folder.rglob("*"))))
            return self.reports
        self.reports = [{"kind": "init", "cwd": "somewhere"}]
        self.assertEqual(self.plays(self.file(), finish(), prove=prove)["reason"], "finish")
        environment, folder, inside = found[0]
        self.assertEqual((folder, inside), (place, ["home", "home/local", "home/roaming", "temp"]))  # beside the world, whose path names nobody
        for name in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
            self.assertTrue(environment[name].startswith(str(place)), name)
        for name in ("ENVIRONMENT_INFO", "CURRENT_DATE", "CLAUDE_MDS", "AUTO_MEMORY", "ORG_MEMORY", "GIT_INSTRUCTIONS"):
            self.assertEqual(environment.get(f"CLAUDE_CODE_DISABLE_{name}"), "1", name)
        self.assertFalse({"USERNAME", "USERDOMAIN", "COMPUTERNAME", play.KEY} & set(environment))
        # A private text in its environment, and one in what it reports.
        for name, reports in ((f"login of {SECRET}", []), ("login", [{"type": "system", "subtype": "init", "account": {"name": SECRET}}])):
            self.setUp()
            (self.folder / name).mkdir()
            self.reports, path = reports, self.file(login=str(self.folder / name))
            with self.assertRaisesRegex(Stop, "private text 1") as raised:
                self.plays(path, finish(), prove=prove)
            self.assertEqual((raised.exception.reason, raised.exception.stops_run, self.started, self.world.exists()), ("private text in reach", True, [], False))
            self.assertNotIn(SECRET, str(raised.exception))

    def test_what_a_client_writes_beside_itself_reaches_no_later_conversation(self):
        """Each conversation has a folder of its own: the trial, the entry and the task, and all of them again when a long unit goes on."""
        def prove(command, environment, folder, tools):
            self.places.append(folder)
            (folder / ".claude").mkdir()
            (folder / "CLAUDE.md").write_text("what the client kept", encoding="utf-8")
            return []
        path = self.file(long=True)
        self.assertEqual(self.plays(path, act(press("U")), rest=lambda: bool(self.api.log.count("end job")), prove=prove)["class"], "paused")
        self.assertEqual(self.plays(path, finish(), prove=prove)["reason"], "finish")
        self.assertEqual([place.name for place in self.places], [f"world-client-{number}" for number in range(1, 7)])

    def test_chance_letters_in_a_signature_are_no_private_text(self):
        """Nobody but the API can read a signature or thinking that it keeps to itself, and a short name stands in some by chance."""
        def report(**block):
            return [{"reply": {"content": [block]}}, {"report": {"type": "assistant", "message": {"content": [block]}}}]
        noise = f"Eq{SECRET}Zk=="
        for block in ({"type": "thinking", "thinking": "", "signature": noise}, {"type": "redacted_thinking", "data": noise}):
            self.setUp()
            self.assertEqual(self.plays(self.file(), finish(), prove=lambda *_: report(**block))["reason"], "finish")
        for block in ({"type": "thinking", "thinking": noise, "signature": "x"}, {"type": "text", "text": noise}, {"type": "image", "data": noise}):
            self.setUp()
            self.assertRaisesRegex(Stop, "private text 1", self.plays, self.file(), finish(), prove=lambda *_: report(**block))

    def test_an_entry_that_was_interrupted_and_more_is_no_pause(self):
        """A person's Ctrl+C in the entry of a long unit rests it, but not if a file of the program changed meanwhile."""
        def interrupted():
            raise KeyboardInterrupt
        result = self.plays(self.file(long=True), finish(), entry=[interrupted])
        self.assertEqual((result["class"], result["reason"], result["stops_run"], result["also"]), ("paused", "interrupted", False, []))
        self.assertEqual(self.plays(self.file(long=True), finish())["reason"], "finish")
        self.setUp()
        path, game = self.file(long=True), self.folder / "program" / "game.exe"

        def spoils():
            game.write_bytes(b"y")
            raise KeyboardInterrupt
        result = self.plays(path, finish(), entry=[spoils])
        self.assertEqual((result["class"], result["reason"], result["stops_run"]), ("infrastructure", "wrong identity", True))
        self.assertEqual(([reason for reason, _ in result["beside"]], result["also"]), (["interrupted"], []))
        game.write_bytes(b"x")  # it is as it was sealed again, and the unit has ended all the same
        self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_r5_4_no_file_beside_the_client_speaks_to_it(self):
        deep = self.folder / "a" / "b"
        deep.mkdir(parents=True)
        found = lambda: [one for one in surroundings.beside(deep) if str(self.folder) in one]
        self.assertEqual(found(), [])
        for place in (deep, self.folder):
            for name in ("CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", ".mcp.json"):
                (place / name).write_text("x")
                self.assertEqual(found(), [str(place / name)])
                (place / name).unlink()
            for name in (".claude", ".git"):
                (place / name).mkdir()
                self.assertEqual(found(), [str(place / name)])
                (place / name).rmdir()
        path = self.file()
        (self.folder / "CLAUDE.md").write_text("x")
        self.assertRaisesRegex(Stop, "CLAUDE.md by itself", self.plays, path, finish())
        self.assertEqual((self.started, self.world.exists()), ([], False))

    def test_r5_1_a_key_that_is_none_is_refused_and_never_shown(self):
        """In every form in which one gets out of a file or a shell, through the whole program, with the standard library's own connection
        up to the socket."""
        class Socket:
            def settimeout(self, _):
                pass

            def sendall(self, data):
                raise OSError(repr(data))  # with all headers

            def close(self):
                pass

        class Honest(http.client.HTTPSConnection):
            def connect(self):
                self.sock = Socket()
        channel, real = paid.channel, play.play
        for number, key in enumerate((f"{FAKE}\n", f"{FAKE}\r", f"{FAKE}\r\n", f"\n{FAKE}", f"{FAKE}\0", f"{FAKE}\u00e9", f"\u4e2d{FAKE}", f"{FAKE}\x7f",
                                      f'"{FAKE}"', f"'{FAKE}'", f" {FAKE}", f"{FAKE}\t", f"{FAKE} {FAKE}", "", FAKE)):
            with self.subTest(number):
                self.setUp()
                path, out, err = self.file("M3", channel="paid"), io.StringIO(), io.StringIO()
                with mock.patch.object(os, "environ", dict(os.environ) | {play.KEY: key}), \
                        mock.patch.object(surroundings, "private", lambda path: [SECRET]), \
                        mock.patch.object(paid, "channel", lambda unit, key: channel(unit, key, Honest)), \
                        mock.patch.object(play, "play", lambda path, rest, **more: real(path, rest, self.api, self.clock, **more)), \
                        contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    play.main([str(path)])
                result = json.loads(out.getvalue())
                self.hidden(out.getvalue(), err.getvalue())
                if key == FAKE:  # a good one, whose connection breaks with every header in the exception's text
                    self.assertEqual([row["why"] for row in self.log("entry-1", "no reply")], ["OSError"] * 4)
                    continue
                self.assertEqual((result["class"], self.started, self.world.exists()), ("not begun", [], False))
                self.assertIn(f"{play.KEY} is not set, or", result["reason"])
                self.assertEqual(spend.Ledger().status()["units"], {})  # nothing was reserved

    def test_a_paid_unit_pays_for_its_entry_too(self):
        path = self.file("M3", channel="paid")
        line, real = fakes.Connection([[finish()], [act(press("U"))], [finish()]]), paid.channel
        with mock.patch.dict(os.environ, {play.KEY: "a-key-that-is-none"}), mock.patch.object(paid, "channel", lambda unit, key: real(unit, key, line)):
            line.turns = iter([[finish()], [], [act(press("U"))], [finish()]])
            result = self.plays(path)
        self.assertEqual((result["reason"], result["entry"]["reason"]), ("finish", "finish"), result)
        status = spend.Ledger().status()
        self.assertEqual((list(status["units"]), status["units"]["run1/M3/1"]["requests"]), (["run1/M3/1"], len(line.bodies)))
        self.assertEqual({body["metadata"]["user_id"] for body in line.bodies}, {"run1/M3/1"})
        self.assertEqual(len({body["system"][0]["text"] for body in line.bodies}), 2)  # two conversations, and neither knows the other
        self.assertIsNone(status["stopped"] or status["units"]["run1/M3/1"]["stopped"])

    def test_m3_alone_is_paid_and_m6_plays_on_the_subscription(self):
        """Owner, 28 December 2026. The guard's cap for M6 stays, and no unit draws on it."""
        for task in ("M1", "M6", "M11"):
            for run in ("run1", "run2", "trial"):
                with self.subTest(task=task, run=run):
                    self.setUp()
                    path = self.file(task, unit=f"{run}/{task}/1", channel="paid")
                    with mock.patch.dict(os.environ, {play.KEY: FAKE}), self.assertRaisesRegex(Stop, "M3 alone is paid"):
                        self.plays(path, finish())
                    self.assertEqual((self.started, self.world.exists(), spend.Ledger().status()["units"]), ([], False, {}))
        self.setUp()
        result = self.plays(self.file("M6"), finish())
        self.assertEqual((result["reason"], result["entry"]["reason"], spend.Ledger().status()["units"]), ("finish", "finish", {}))

    def option(self, **more):
        """What the unit's file says of the private record, whose folder lies nowhere near the others."""
        if not hasattr(self, "root"):
            place = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
            self.addCleanup(place.cleanup)
            self.root = Path(place.name).resolve() / "records"
            self.root.mkdir()
        return {"record": {"folder": str(self.root)} | more}

    def test_1_each_attempt_has_a_folder_of_its_own_and_nothing_names_it(self):
        words = "what the solver typed"
        result = self.plays(self.file(**self.option()), act({"do": "type", "text": words}), finish(words))
        self.assertEqual((result["reason"], result["record"], result["entry"]["record"]), ("finish", "kept", "kept"), self.log("evidence", "record"))
        folders = sorted(self.root.iterdir())
        self.assertEqual([re.sub("[0-9a-f]{32}$", "*", folder.name) for folder in folders], ["run1.M1.1.entry-1-1-*", "run1.M1.1.evidence-1-*"])
        self.assertEqual({path.name for folder in folders for path in folder.iterdir()}, {"stream.jsonl", "choices.jsonl"})
        self.assertEqual([(set(environment) - {"M600_EVENTS_DIR"} >= {"M600_EVIDENCE"}, len(given)) for (_, environment, *_), given in zip(self.started, self.given)], [(True, 1)] * 2)
        names = [str(self.root), self.root.as_posix(), *(folder.name for folder in folders), "records", "stream.jsonl", "choices.jsonl", "ends-1"]
        reach = [json.dumps(self.said, default=str), json.dumps(self.started, default=str), *(path.read_text("latin-1") for path in self.folder.rglob("*")
                 if path.is_file() and "world" in path.relative_to(self.folder).parts[0]), *map(str, self.folder.glob("world*/**/*"))]
        reach += [row["text"] for part in ("evidence", "entry-1") for row in self.log(part, "told")]
        for name in names:
            self.assertFalse([text for text in reach if json.dumps(name)[1:-1] in text or name in text], name)
        for folder in folders:
            head = json.loads((folder / "stream.jsonl").read_bytes().split(b"\n")[0])
            self.assertEqual((head["unit"], head["build"], head["fixture"]), ("run1/M1/1", spend.Ledger().marked("run1.program")[1], fixtures.digest(self.folder / "made" / "M1")))
        self.assertEqual(len({(folder / "stream.jsonl").read_bytes().split(b"\n")[0] for folder in folders}), 2)

    def test_1_a_program_that_shows_where_the_record_lies_stops_the_run(self):
        def tells():
            (self.world / "session" / "history").write_text(f"saved in {self.root.as_posix()}/x", encoding="utf-8")
            return act(press("U"))
        result = self.plays(self.file(**self.option()), tells, finish())
        self.assertEqual((result["reason"], result["stops_run"], len(self.log("evidence", "seen"))), ("private text in reach", True, 1))

    def test_1_the_record_lies_apart_from_all_that_the_solvers_side_reaches(self):
        path, beside = self.file(**self.option()), self.folder / "beside the world"
        beside.mkdir()
        for place in (self.folder, beside, self.folder / "program", self.folder / "login", self.folder / "made" / "M1", self.folder.parent, ROOT / "renderer", ROOT):
            with self.subTest(place.name), self.assertRaisesRegex(Stop, "private record"):
                self.plays(self.file(**self.option(folder=str(place))))
        far = self.root / "far"
        far.mkdir()
        for name in ("world", "program", "login"):  # and each of them alone, somewhere else than the unit's folder
            with self.assertRaisesRegex(Stop, "private record"):
                private_record.apart(far, [self.folder / "unit", far / name if name == "world" else far.parent])
        self.assertEqual(private_record.apart(far, [self.folder]), far)
        for more in ({"folder": str(self.root / "nowhere")}, {"folder": "relative"}, {"kernel": 1}, {"more": 1}):
            with self.assertRaisesRegex(Stop, "fixture"):
                self.plays(self.file(**self.option(**more)))
        self.assertEqual((path.exists(), self.started, self.world.exists(), list(self.root.iterdir())), (True, [], False, [far]))

    def test_6_a_record_that_is_lost_in_the_entry_ends_the_unit(self):
        """No task begins after it, now or at another start, however the entry itself ended."""
        def harm():
            for folder in self.root.iterdir():
                shutil.rmtree(folder)
        for long, turn, reason in ((False, act(press("U"), press("R")), "incomplete evidence"), (True, act(press("U")), "incomplete evidence"),
                                   (False, finish(), "finish"), (True, finish(), "finish")):
            with self.subTest(long=long, reason=reason):
                self.setUp()
                path = self.file(long=long, **self.option())
                result = self.plays(path, finish(), entry=[lambda: harm() or turn, finish()], ask=lambda *_: self.fail("a question is a request too"))
                self.assertEqual((result["reason"], result["class"], result["stops_run"], result["record"]), ("incomplete evidence", "infrastructure", False, "lost"))
                self.assertEqual("finish" in [one for one, _ in result["also"]], reason == "finish")
                self.assertEqual([row["reason"] for row in self.log("entry-1", "result")], [reason])
                self.assertEqual(self.log("entry-1", "became"), [])
                self.assertEqual(([part for part, *_ in self.said], (self.folder / "evidence" / "log-1.jsonl").exists()), (["entry"], False))
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())
                self.assertEqual(len(self.started), 1)

        def stops():
            harm()
            raise Stop("interrupted")
        self.setUp()  # a person's stop is no pause of such a unit
        path = self.file(long=True, **self.option())
        result = self.plays(path, entry=[stops])
        self.assertEqual((result["reason"], result["class"], result["stops_run"], result["record"]), ("incomplete evidence", "infrastructure", True, "lost"))
        self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_6_a_task_that_finished_and_lost_its_record_is_not_played_again(self):
        path = self.file(**self.option())
        result = self.plays(path, act(press("U")), lambda: [shutil.rmtree(folder) for folder in self.root.iterdir()] and finish())
        self.assertEqual((result["reason"], result["class"], result["stops_run"], result["record"], result["entry"]["record"]), ("finish", "finished", False, "lost", "kept"))
        self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())
        self.assertEqual(len(self.started), 2)

    def test_7_without_the_option_nothing_is_there(self):
        self.option()
        self.assertEqual(self.plays(self.file(unit="trial/M1/1"), act(press("U")), finish())["reason"], "finish")
        self.assertEqual((self.given, [name for _, environment, *_ in self.started for name in environment if "EVIDENCE" in name]), ([(), ()], []))
        self.assertEqual((self.log("evidence", "record"), list(self.root.iterdir())), ([], []))

    def test_a_file_that_does_not_hold_what_it_has_to(self):
        for more in ({"channel": "api"}, {"unit": "M1"}, {"unit": "run1/M99/1"}, {"world": "relative"}, {"long": 1}, {"more": 1},
                     {"login": str(self.folder / "nowhere")}, {"command": []}, {"command": ["C:/other.exe"]}, {"command": ["{program}/../other.exe"]},
                     {"command": ["{program}/game.exe"]}, {"safe": "yes"}, {"ready": {"build": "b", "session": "s", "services": []}},
                     {"command": ["{program}/game.exe", "--path", "C:/other", "--log-file", "{events}/godot.log"]},
                     *({"environment": one} for one in ({"M600_HOST_DLL": "C:/other/host.dll"}, {"M600_HOST_DLL": "{program}/../host.dll"},
                                                        {"M600_ASSETS": "\\\\there\\assets"}, {"M600_BUILD_IDENTITY": "b"}, {"M600_SESSION_DIR": "{world}/other"},
                                                        {"m600_safe_mode": "0"}, {"M600_OVERLAY_DIR": "{program}/overlay"}, {"M600_UNIT": "0"}))):
            with self.assertRaisesRegex(Stop, "fixture"):
                self.plays(self.file(**more))
        with mock.patch.dict(os.environ, clear=False), self.assertRaisesRegex(Stop, "ANTHROPIC_API_KEY is not set"):
            os.environ.pop("ANTHROPIC_API_KEY", None)
            self.plays(self.file("M3", channel="paid"))
        path = self.file("M6")
        for practice in ("M6/../M1.json", "M5/practice/fixture.json", "M6/practice/none.json", str(self.folder / "made" / "M6" / "practice" / "fixture.json")):
            state = start("M6") | {"task": "M6", "files_digest": fixtures.digest(self.folder / "made" / "M6"), "practice_fixture": practice}
            (self.folder / "made" / "M6.json").write_text(json.dumps(state))
            with self.assertRaisesRegex(Stop, "practice copy"):
                self.plays(path)
        self.assertFalse(self.world.exists())  # nothing of the unit has begun
        (spend.LEDGER).unlink()
        self.assertRaises(spend.Damaged, self.plays, self.file())

    def test_what_the_command_line_answers(self):
        path = self.file()
        for result, code in (({"class": "finished", "stops_run": False}, 0), ({"class": "paused", "stops_run": False}, 0),
                             ({"class": "solver", "stops_run": False}, 1), ({"class": "infrastructure", "stops_run": True}, 2),
                             ({"class": "finished", "stops_run": False, "record": "kept", "entry": {"record": "kept"}}, 0),
                             ({"class": "finished", "stops_run": False, "record": "lost", "entry": {"record": "kept"}}, 1),
                             ({"class": "finished", "stops_run": False, "record": "kept", "entry": {"record": "open"}}, 1)):
            with mock.patch.object(play, "play", lambda *_, **__: result), mock.patch("builtins.print"):
                self.assertEqual(play.main([str(path)]), code)
        fakes.product(self.folder / "second")
        with mock.patch("builtins.print"), mock.patch.object(window, "Api", lambda: self.api):
            self.assertEqual([play.main(["seal", "run2", str(self.folder / "second")]) for _ in range(2)], [0, 1])
        with mock.patch("builtins.print") as printed:
            self.assertEqual(play.main([str(self.folder / "none.json")]), 2)
        self.assertEqual(json.loads(printed.call_args[0][0])["class"], "not begun")



class Calls(Case):
    """calls.py: how many calls of Codex a formal run may still have. Nobody calls it here."""

    def setUp(self):
        Case.setUp(self)
        spend.Ledger().create()

    def place(self, run="run1"):
        return spend.LEDGER.with_name("codex") / f"{run}.jsonl"

    def test_a_run_has_as_many_calls_as_were_written_down_and_no_more(self):
        self.assertRaisesRegex(Stop, "budget refused", calls.take, "run1/M1/1")  # nobody has said how many
        calls.begin("run1", 2, 1400)
        calls.begin("run2", 1, 1400)
        self.assertEqual([calls.take(unit) for unit in ("run1/M1/1", "run1/M2/1")], [1, 2])
        self.assertRaisesRegex(Stop, "budget refused.*2 of 2", calls.take, "run1/M3/1")
        self.assertEqual(calls.take("run2/M1/1"), 1)  # each run has its own share, and none gets the other's
        self.assertRaisesRegex(Stop, "budget refused", calls.take, "run2/M1/2")
        self.assertRaisesRegex(Stop, "written down already", calls.begin, "run1", 9, 1400)
        self.assertEqual(calls.taken("run1"), (2, 2))

    def test_only_a_formal_run_has_calls(self):
        for bad in ("run3", "trial", "run-1", "", "run1/M1/1"):
            self.assertRaises(Stop, calls.begin, bad, 1, 1400)
        for bad in (0, -1, True, 1.5, "9", 10_001):
            self.assertRaises(Stop, calls.begin, "run1", bad, 1400)
        calls.begin("run1", 1, 1400)
        for bad in ("run3/M1/1", "trial/M1/1", "run1", "run1/M1", "run2/M1/1"):
            self.assertRaises(Stop, calls.take, bad)
        self.assertEqual(calls.taken("run1"), (0, 1))

    def test_a_driver_that_dies_leaves_too_much_taken_and_never_too_little(self):
        """It dies at each step between its decision and the call: the next one counts on from there."""
        calls.begin("run1", 4, 1400)
        for name, target, number in (("_append", spend.Ledger, 2), ("replaced", spend, 4)):
            with mock.patch.object(target, name, side_effect=Died):
                self.assertRaises(Died, calls.take, "run1/M1/1")
                self.assertRaises(Died, calls.take, "run1/M1/1")  # and the next one too, before it has counted anything
            self.assertEqual(calls.take("run1/M1/1"), number)
        self.assertRaisesRegex(Stop, "budget refused", calls.take, "run1/M1/1")

    def test_a_line_that_was_cut_off_or_changed_or_a_file_that_is_gone_frees_nothing(self):
        def cut(data): return data[:-5]
        def shorter(data): return b"".join(data.splitlines(True)[:-1])
        def changed(data): return data.replace(b'"calls":2', b'"calls":9')
        def older(data): return data.splitlines(True)[0]
        for change in (cut, shorter, changed, older, None):
            with self.subTest(change and change.__name__):
                self.setUp()
                calls.begin("run1", 2, 1400)
                calls.take("run1/M1/1")
                calls.take("run1/M1/1")
                path = self.place()
                if change:
                    self.assertNotEqual(change(path.read_bytes()), path.read_bytes())
                path.write_bytes(change(path.read_bytes())) if change else path.unlink()
                self.assertRaisesRegex(Stop, "damaged evidence", calls.take, "run1/M1/1")
                self.assertRaises(Stop, calls.begin, "run1", 9, 1400)
        (spend.LEDGER.with_name("units") / "run1.codex.json").unlink()
        self.assertRaises((Stop, spend.Damaged), calls.begin, "run1", 9, 1400)

    def say(self, *argv: str) -> tuple[int, str]:
        with mock.patch("builtins.print") as printed:
            return calls.main(list(argv)), "\n".join(str(call[0][0]) for call in printed.call_args_list)

    def test_the_balance_before_and_after_a_run_is_kept_with_its_time(self):
        """No call says what it cost. The owner reads the balance twice, and nothing here reads an account."""
        self.assertIn("nobody has said", self.say("after", "run1", "1400")[1])
        with mock.patch.object(calls.time, "time", return_value=1_000.0):
            self.assertEqual(self.say("begin", "run1", "20", "5600.5")[0], 0)
        self.assertEqual(self.say("begin", "run1", "20", "7000"), (2, self.say("begin", "run1", "20", "7000")[1]))  # a second one is refused
        self.assertIn("written down already", self.say("begin", "run1", "20", "7000")[1])
        calls.take("run1/M5/1")
        self.assertIn("after the run: not written down", self.say("status", "run1")[1])
        with mock.patch.object(calls.time, "time", return_value=5_000.0):
            self.assertEqual(self.say("after", "run1", "4200")[0], 0)
        rows = [json.loads(line) for line in self.place().read_bytes().splitlines()]
        self.assertEqual([(row["at"], row.get("credits")) for row in rows[::2]], [(1000.0, 5600.5), (5000.0, 4200)])
        self.assertEqual(calls.taken("run1"), (1, 20))  # it is no call
        said = self.say("status", "run1")[1]
        self.assertRegex(said, r"1 of 20 calls are made\nbefore the run: 5600.5 credits, .*\nafter the run: 4200 credits, ")
        # A call after it makes the second number too old, and the record says so until the balance is read again.
        self.assertEqual(calls.take("run1/M6/1"), 2)
        self.assertIn("after the run: not written down since the last call", self.say("status", "run1")[1])
        self.assertEqual(self.say("after", "run1", "4100")[0], 0)
        self.assertIn("after the run: 4100 credits", self.say("status", "run1")[1])
        self.assertEqual([json.loads(line).get("credits") for line in self.place().read_bytes().splitlines()], [5600.5, None, 4200, None, 4100])

    def test_a_balance_is_a_number_and_a_run_without_one_says_so(self):
        for bad in ("", "much", "-1", "nan", "inf", "1e999", "5,600"):
            self.assertEqual((self.say("begin", "run1", "20", bad)[0], self.place().exists()), (2, False), bad)
        self.assertEqual(self.say("begin", "run1", "20")[0], 2)  # the balance is not forgotten in silence
        self.assertFalse(self.place().exists())
        calls.add("run1", self.place(), [], {"format": calls.FORMAT, "run": "run1", "calls": 2})  # as run 1 has it
        self.assertEqual([calls.take("run1/M1/1"), calls.take("run1/M1/1")], [1, 2])
        self.assertRaisesRegex(Stop, "budget refused.*2 of 2", calls.take, "run1/M1/1")
        self.assertIn("before the run: not written down", self.say("status", "run1")[1])
        self.assertEqual(self.say("after", "run1", "-3")[0], 2)
        self.assertEqual(calls.taken("run1"), (2, 2))
        self.assertEqual(self.say("status", "run2"), (0, "0 of 0 calls are made"))

    def test_a_balance_frees_no_call(self):
        calls.begin("run1", 1, 1400)
        calls.after("run1", 1400)
        self.assertEqual(calls.take("run1/M1/1"), 1)
        calls.after("run1", 1300)
        self.assertRaisesRegex(Stop, "budget refused.*1 of 1", calls.take, "run1/M1/1")

    def test_the_call_starts_only_when_it_is_counted(self):
        calls.begin("run1", 1, 1400)
        ran = []

        def run(command, **_):
            ran.append((command, calls.taken("run1")))
            return subprocess.CompletedProcess(command, 3)
        with mock.patch.object(calls.subprocess, "run", run), mock.patch("builtins.print"):
            self.assertEqual(calls.main(["call", "run1/M1/1", "--kind", "review", "--packet", "p.md"]), 3)
            self.assertEqual(calls.main(["call", "run1/M1/1", "--kind", "review", "--packet", "p.md"]), 2)
        self.assertEqual(ran, [([sys.executable, str(ROOT / "tools" / "agents" / "codex_review.py"), "--kind", "review", "--packet", "p.md"], (1, 1))])


class LongUnits(Case):
    """Long units ES and EJ: channel, long flag, open limits/orbits refusal, trial limits, unit names, and leaks."""

    TRIAL_LIMITS = {"decisions": 10, "actions": 40, "minutes": 10}
    setUp = Play.setUp
    file = Play.file
    plays, log, option = Play.plays, Play.log, Play.option

    def test_long_unit_refused_on_paid_channel_before_start(self):
        for task in ("ES", "EJ"):
            with self.subTest(task=task):
                self.setUp()
                path = self.file(task, unit=f"trial/{task}/1", channel="paid", long=True, limits=self.TRIAL_LIMITS)
                with mock.patch.dict(os.environ, {play.KEY: FAKE}):
                    with self.assertRaisesRegex(Stop, "subscription"):
                        self.plays(path, finish())
                self.assertEqual((self.started, self.world.exists(), spend.Ledger().status()["units"]), ([], False, {}))

    def test_scored_long_unit_refused_with_open_limits_or_orbits(self):
        undecided = check.load_long()
        for one in undecided["tasks"]:
            one["limits"] = dict.fromkeys(one["limits"])
        undecided["tasks"][0]["orbits"] = None
        for task, run, expected in (
            ("ES", "run1", ("decisions", "actions", "minutes", "orbits")),
            ("EJ", "run1", ("decisions", "actions", "minutes")),
            ("ES", "run2", ("decisions", "actions", "minutes")),
            ("EJ", "run2", ("decisions", "actions", "minutes")),
        ):
            with self.subTest(task=task, run=run):
                self.setUp()
                path = self.file(task, unit=f"{run}/{task}/1", long=True)
                # Run 1 on a file in which nothing is decided; run 2 on the file as it is, whose limits are those of run 1.
                with mock.patch.object(check, "load_long", return_value=undecided if run == "run1" else check.load_long()), \
                        self.assertRaises(Stop) as raised:
                    self.plays(path, finish())
                for name in expected:
                    self.assertIn(name, raised.exception.note)
                self.assertEqual((self.started, self.world.exists()), ([], False))
        # Even if ES limits are decided, run1 still refuses while orbits is null.
        self.setUp()
        doc = check.load_long()
        filled = copy.deepcopy(doc)
        filled["tasks"][0] |= {"limits": dict(self.TRIAL_LIMITS), "orbits": None}
        path = self.file("ES", unit="run1/ES/1", long=True)
        with mock.patch.object(check, "load_long", return_value=filled), self.assertRaisesRegex(Stop, "orbits"):
            self.plays(path, finish())
        # A scored unit cannot supply its own limits in the unit file.
        for task in ("ES", "EJ"):
            self.setUp()
            path = self.file(task, unit=f"run1/{task}/1", long=True, limits=self.TRIAL_LIMITS)
            with self.assertRaisesRegex(Stop, "trial"):
                self.plays(path, finish())
        # A trial unit without limits is refused; with limits of its own it plays cleanly.
        for task in ("ES", "EJ"):
            self.setUp()
            path = self.file(task, unit=f"trial/{task}/1", long=True)
            with mock.patch.object(check, "load_long", return_value=undecided), self.assertRaisesRegex(Stop, "decisions"):
                self.plays(path, finish())
            self.setUp()
            path = self.file(task, unit=f"trial/{task}/1", long=True, limits=self.TRIAL_LIMITS)
            result = self.plays(path, finish())
            self.assertEqual(result["reason"], "finish")

    def test_another_screen_than_the_sealed_one_costs_no_unit(self):
        """Somebody changed the scale or plugged in another screen. No unit begins on it, short or long, and each does once that is put back."""
        for long in (False, True):
            for name in play.SHOWN:
                with self.subTest(long=long, name=name):
                    self.setUp()
                    path, sealed_ = self.file(long=long), self.api.shows
                    self.api.shows = sealed_ | {name: sealed_[name] + 24}
                    if long:
                        result = self.plays(path, finish())
                        self.assertEqual((result["class"], result["reason"]), ("paused", "wrong size"))
                        self.assertIn(name, result["note"])
                    else:
                        with self.assertRaisesRegex(Stop, f"wrong size.*as it was sealed: {name}") as raised:
                            self.plays(path, finish())
                        self.assertTrue(play.refused(raised.exception)["again"])
                    self.assertEqual((self.started, self.world.exists(), self.log("evidence"), self.log("entry-1")), ([], False, [], []))
                    self.api.shows = sealed_
                    self.assertEqual(self.plays(path, finish())["reason"], "finish")

    def test_a_long_unit_outlives_another_card_screen_and_lost_customisations(self):
        """What somebody can put right, or a power cut tore, is no end of a unit of 100 hours. That the solver played without its customisations
        stands in the evidence."""
        def played(**more):
            self.setUp()
            path = self.file(long=True, **more)
            rest = iter([False, True, True])
            self.assertEqual(self.plays(path, act(press("U")), rest=lambda: next(rest, True))["class"], "paused")
            return path
        for change in ("card", "screen"):
            with self.subTest(change):
                path, was, real = played(), self.logged, self.api.screen
                if change == "card":
                    self.logged = fakes.LOG.format("Card 2")
                else:
                    self.api.screen = lambda handle=None: real(handle) | ({"dpi": 144} if handle else {})
                result = self.plays(path, finish())
                self.assertEqual((result["class"], result["reason"], result["stops_run"]), ("paused", "incomplete evidence", False))
                self.assertIn(change, result["note"])
                self.assertEqual(self.said, [])
                self.logged, self.api.screen = was, real
                self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.setUp()
        fakes.product(self.folder / "program")
        (self.folder / "program" / "overlay").mkdir()
        (self.folder / "program" / "overlay" / "overlay.json").write_text("{}")
        path, rest = self.file(long=True, safe=False), iter([False, True, True])
        self.assertEqual(self.plays(path, act(press("U")), rest=lambda: next(rest, True))["class"], "paused")
        real = self.api.start

        def start_(command, environment, folder, *given):  # the program finds the file torn, and lays it aside
            (Path(environment["M600_OVERLAY_DIR"]) / "overlay.set-aside-1.json").write_text("{}")
            return real(command, environment, folder, *given)
        self.api.start = start_
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        self.assertEqual([row["facts"]["overlay"] for row in self.log("evidence", "opened")][-1], "laid aside")

    def test_a_unit_is_not_over_before_its_private_record_is_closed(self):
        """The solver has finished, and the disk does not let the record be closed. A result would be the last word, and no later start would close it, so
        there is none yet: the next start does both, and asks the solver nothing."""
        for left in (1, 3):
            with self.subTest(starts=left):
                self.setUp()
                path, real, fails = self.file(long=True, record=self.option()["record"]), private_record.Record.closed, itertools.count(1)

                def closed(recorder, used):
                    if "task" in [part for part, *_ in self.said] + done and next(fails) <= left:
                        raise OSError("the disk does not answer")
                    return real(recorder, used)
                done = []
                with mock.patch.object(private_record.Record, "closed", closed):
                    for number in range(left):
                        result = self.plays(path, finish())
                        done = ["task"]
                        self.assertEqual((result["class"], result["reason"], result["record"], result["stops_run"]), ("paused", "incomplete evidence", "open", False))
                        self.assertEqual(self.log("evidence", "result"), [])
                        self.assertEqual(len(self.said), 0 if number else 2)
                    result = self.plays(path, finish())
                self.assertEqual((result["class"], result["reason"], result["record"], self.said), ("finished", "finish", "kept", []))
                self.assertEqual(len(self.log("evidence", "result")), 1)
                self.assertRaisesRegex(Stop, "the unit has ended", self.plays, path, finish())

    def test_run_1_plays_both_long_units_with_the_owners_limits(self):
        for number, limits in enumerate(({"decisions": 1000, "actions": 6000, "minutes": 1500}, {"decisions": 600, "actions": 3600, "minutes": 900})):
            task = check.LONG_IDS[number]
            with self.subTest(task=task):
                self.setUp()
                result = self.plays(self.file(task, unit=f"run1/{task}/1", long=True), finish())
                self.assertEqual((result["reason"], self.log("evidence", "began")[0]["pins"]["limits"]), ("finish", limits))
                prompt = next(p for part, p, _ in self.said if part == "task")
                self.assertEqual(("O06, O22, O21" in prompt, "O06" in prompt), (task == "ES", task == "ES"))

    def test_a_trial_may_have_the_words_of_run_2_and_a_formal_unit_only_its_own(self):
        """So run 2's words are tried before they count. Its long units need the owner's limits, or a trial's own; a formal one can bring neither."""
        self.setUp()
        self.assertEqual(self.plays(self.file("ES", unit="trial/ES/1", long=True, words="run2", limits=self.TRIAL_LIMITS), finish())["reason"], "finish")
        prompt = next(p for part, p, _ in self.said if part == "task")
        self.assertEqual(("at most 900 commits" in prompt, "O06" in prompt), (True, False))
        for more, why in (({"unit": "trial/ES/2", "words": "run2"}, "decisions, actions, minutes must be decided"), ({"unit": "trial/ES/3", "words": "run3"}, "words"),
                          ({"unit": "run2/ES/1"}, "decisions, actions, minutes must be decided"), ({"unit": "run2/ES/2", "words": "run2"}, "words"),
                          ({"unit": "run1/ES/1", "words": "run2"}, "words")):
            with self.subTest(more=more):
                self.setUp()
                with self.assertRaisesRegex(Stop, why):
                    self.plays(self.file("ES", long=True, **more), finish())
                self.assertEqual((self.started, self.world.exists()), ([], False))
        for run, limits in (("run1", {"decisions": 15, "actions": 80, "minutes": 15}), ("run2", {"decisions": 23, "actions": 120, "minutes": 23})):
            self.setUp()
            self.assertEqual(play.read(self.file("M1", unit=f"{run}/M1/1"))[1]["limits"], limits)

    def test_the_first_row_names_the_text_that_the_solver_got(self):
        """The judge holds M2 to the words that `tasks` and `tasks_digest` name, and both stand in each `began` row alike, as the file lies on the disk."""
        whole = record.sha((FOLDER / "tasks.json").read_bytes())
        for more, version, words in (({}, 1, "the panel change"), ({"words": "run2"}, 2, "the stored arrangement")):
            with self.subTest(more=more):
                self.setUp()
                self.assertEqual(self.plays(self.file("M2", unit="trial/M2/1", **more), finish())["reason"], "finish")
                began = [row["pins"] for part in ("entry-1", "evidence") for row in self.log(part, "began")]
                self.assertEqual([(pins["tasks"], pins["tasks_digest"]) for pins in began], [(version, whole)] * 2)
                self.assertIn(words, next(p for part, p, _ in self.said if part == "task"))
        self.setUp()
        path = self.file(long=True)
        self.assertEqual(self.plays(path, act(press("U")), rest=lambda: bool(self.api.log.count("end job")))["class"], "paused")
        self.assertEqual(self.plays(path, finish())["reason"], "finish")
        began = [row["pins"] for row in self.log("evidence", "began")]
        self.assertEqual([(pins["tasks"], pins["tasks_digest"]) for pins in began], [(1, record.sha((FOLDER / "long_units.json").read_bytes()))] * 2)

    def test_long_flag_required_for_long_units_and_refused_for_m_units(self):
        for task in ("ES", "EJ"):
            self.setUp()
            path = self.file(task, unit=f"trial/{task}/1", long=False, limits=self.TRIAL_LIMITS)
            with self.assertRaisesRegex(Stop, "long"):
                self.plays(path, finish())
            self.assertEqual((self.started, self.world.exists()), ([], False))
        for task in ("M1", "M3"):
            self.setUp()
            path = self.file(task, long=True)
            with self.assertRaisesRegex(Stop, "long"):
                self.plays(path, finish())
            self.assertEqual((self.started, self.world.exists()), ([], False))

    def test_unit_names_and_calls_accept_es_ej_and_reject_es1_mes(self):
        calls.begin("run1", 4, 1400)
        self.assertEqual(calls.take("run1/ES/1"), 1)
        self.assertEqual(calls.take("run1/EJ/1"), 2)
        for bad in ("run1/ES1/1", "run1/MES/1", "run1/EJ4/1"):
            with self.assertRaisesRegex(Stop, "budget refused"):
                calls.take(bad)
            with self.assertRaisesRegex(Stop, "fixture"):
                self.plays(self.file("ES", unit=bad, long=True))

    def test_long_unit_opening_never_leaks_seed_hidden_ej_or_packet(self):
        ej_doc = json.loads((FOLDER / "ej_words.json").read_text(encoding="utf-8"))
        hidden_names = [row["name"] for row in ej_doc["states"] if row["hidden"]]
        all_seeds = [str(row["how"]["seed"]) for row in ej_doc["states"]]
        packet_lines = [line.strip() for line in (FOLDER / "packet.md").read_text(encoding="utf-8").splitlines()
                        if len(line.strip()) >= 40 and not line.startswith("|")]
        es_seed = check.es_seed()
        for task in ("ES", "EJ"):
            self.setUp()
            path = self.file(task, unit=f"trial/{task}/1", long=True, limits=self.TRIAL_LIMITS)
            self.assertEqual(self.plays(path, finish())["reason"], "finish")
            prompt = next(p for part, p, _ in self.said if part == "task")
            self.assertNotIn(str(es_seed), prompt)
            for name in hidden_names:
                self.assertNotIn(name, prompt)
            for seed in all_seeds:
                self.assertIsNone(re.search(rf"(?<!\d){re.escape(seed)}(?!\d)", prompt), (task, seed))
            for line in packet_lines:
                self.assertNotIn(line, prompt)
            if task == "EJ":
                self.assertIn("height 4", prompt)
                self.assertIn("document", prompt)


if __name__ == "__main__":
    unittest.main()
