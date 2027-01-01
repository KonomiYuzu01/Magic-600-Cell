"""The player of walks that name controls (renderer/shell/walk.py), against a list that the test writes and a window that it makes up. No window, no
input and no program: what the real window does with a walk is seen where the walk is played."""
from __future__ import annotations

import ast
import json
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell"))
import walk  # noqa: E402

WINDOW, OTHER = 77, 99


def control(name: str, at=(100, 100, 80, 30), **more) -> dict:
    return {"name": name, "part": name.split(".")[0], "kind": "button", "words": name.split(".")[-1], "at": list(at),
            "press": [at[0] + at[2] // 2, at[1] + at[3] // 2], "enabled": True, "focused": False} | more


class Machine:
    """A clock that only runs while somebody sleeps, a program that writes its list, and a window that takes input."""

    def __init__(self, folder: Path, *places: dict) -> None:
        self.now, self.later, self.sent, self.at = 0.0, [], [], (0, 0)
        self.listing, self.places, self.number = folder / "places.json", list(places), 0
        self.on, self.fronts, self.lies_over, self.slow, self.code, self.touched, self.ends = {}, WINDOW, None, 0.0, None, False, 0
        self.put()

    # the program
    def put(self, *places: dict) -> None:
        self.places, self.number = list(places) or self.places, self.number + 1
        names = [one["name"] for one in self.places]
        listed = [one | ({"twice": True} if names.count(one["name"]) > 1 else {}) for one in self.places]
        self.listing.write_text(json.dumps({"format": walk.FORMAT, "n": self.number, "process": 1, "windows": [[WINDOW, 1280, 720]], "places": listed}), encoding="utf-8")

    def after(self, seconds: float, what) -> None:
        self.later.append((self.now + seconds, what))

    # the clock
    def monotonic(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.now += seconds
        for one in sorted((one for one in self.later if one[0] <= self.now), key=lambda one: one[0]):
            self.later.remove(one)
            one[1]()

    # window.Api
    def windows(self): return [WINDOW]
    def front(self): return self.fronts
    def bring_to_front(self, handle): self.fronts = handle
    def size(self, _): return 1280, 720
    def on_screen(self, _, x, y): return x + 1000, y + 500
    def under(self, x, y): return self.lies_over or WINDOW
    def pointer(self): return self.at
    def draw(self, _, width, height): return bytes(4 * width * height)

    def answers(self, _):
        self.now += self.slow
        return True

    def ask_to_close(self, _):
        self.on.get("close", lambda: self.after(.2, lambda: setattr(self, "code", 0)))()

    def send(self, event: tuple) -> bool:
        self.sent.append(event)
        if event[0] == "move":
            self.at = event[1:]
        self.on.get(event, lambda: None)()
        return True

    @property
    def clicked(self) -> list[tuple[int, int]]:
        """Where the button went down, in pixels of the window."""
        places, at = [], None
        for event in self.sent:
            if event[0] == "move":
                at = (event[1] - 1000, event[2] - 500)
            elif event[0] == "button" and event[2]:
                places.append(at)
        return places


class Walks(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="walk-test-")
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def machine(self, *places: dict) -> Machine:
        self.made = Machine(self.folder, *places)
        return self.made

    def play(self, text: str, limit: float = 90) -> str | None:
        """Plays these steps against the machine; the answer is why they did not go."""
        path = self.folder / "one.py"
        path.write_text("def walk():\n" + "".join(f"    {line}\n" for line in text.splitlines()), encoding="utf-8")
        _, steps, code = walk.read(path)
        made = self.made
        self.walk = walk.Walk(made, made.listing, self.folder, lambda: made.code, lambda: made.touched, limit, made, lambda _: None)
        return walk.run(self.walk, steps, code)

    def held(self) -> list[tuple]:
        down = []
        for event in self.made.sent:
            if event[0] in ("key", "button", "letter"):
                down = down + [event[:-1]] if event[-1] else [one for one in down if one != event[:-1]]
        return down

    def test_a_press_goes_to_the_control_that_has_the_name_or_runs_the_command(self):
        self.machine(control("bar.undo", row="session.undo"), control("bar.find", (300, 10, 40, 20)))
        self.assertIsNone(self.play('press("bar.find")\npress("session.undo")'))
        self.assertEqual(self.made.clicked, [(320, 20), (140, 115)])
        self.assertEqual(self.held(), [])

    def test_what_is_not_there_fails_within_three_seconds_with_the_nearest_names(self):
        self.machine(control("locks.add"), control("locks.layer.Pieces"), control("bar.find"))
        why = self.play('press("locks.ad")')
        self.assertIn('line 2, press(\'locks.ad\'): there is no such control. Nearest: locks.add', why)
        self.assertEqual(self.made.clicked, [])
        self.assertTrue(walk.WAIT <= self.made.now < walk.WAIT + .2, self.made.now)
        self.assertEqual(len(self.walk.places), 3)  # the last list is still there to be written down

    def test_a_press_waits_until_the_control_is_there_enabled_and_still(self):
        made = self.machine(control("a.other"))
        made.after(.5, lambda: made.put(control("a.go", (0, 0, 40, 20), enabled=False)))
        for step in range(6):
            made.after(1 + step / 5, lambda step=step: made.put(control("a.go", (step * 50, 200, 40, 20))))
        self.assertIsNone(self.play('press("a.go")'))
        self.assertEqual(made.clicked, [(270, 210)])
        self.assertGreaterEqual(made.now, 2 + walk.STILL)
        self.assertEqual(len([one for one in made.sent if one[0] == "move"]), 1, "the pointer ran after a control that was still moving")

    def test_a_name_that_two_have_is_never_pressed_unless_their_words_tell_them_apart(self):
        made = self.machine(control("history.show", words="Moves"), control("history.show", (400, 100, 80, 30), words="Layout"))
        self.assertIn("2 controls have this name", self.play('press("history.show")'))
        self.assertIn("2 controls have this name", self.play('see("history.show")'))
        self.assertEqual(made.clicked, [])
        self.assertIsNone(self.play('press("history.show", words="Layout")'))
        self.assertEqual(made.clicked, [(440, 115)])

    def test_what_is_disabled_covered_or_outside_is_not_pressed(self):
        hidden = control("a.covered", covered=True)
        del hidden["press"]
        reading = control("a.reading", kind="text")
        del reading["press"]
        made = self.machine(hidden, reading, control("a.off", enabled=False), control("a.outside", (1270, 100, 80, 30)))
        for name, why in (("a.covered", "it is covered"), ("a.reading", "nothing to press"), ("a.off", "disabled"), ("a.outside", "outside the window")):
            self.assertIn(why, self.play(f'press("{name}")'), name)
        self.assertEqual(made.sent, [])

    def test_a_window_that_lies_over_the_control_gets_no_press(self):
        made = self.machine(control("a.go"))
        made.lies_over = OTHER
        self.assertIn("another window lies over it", self.play('press("a.go")'))
        made.lies_over = None
        made.on[("move", 1140, 615)] = lambda: made.after(.1, lambda: setattr(made, "lies_over", OTHER))
        self.assertIn("another window came over it", self.play('press("a.go")'))
        self.assertEqual(made.clicked, [])
        made.lies_over, made.fronts, made.on = None, OTHER, {}
        self.assertIn("another program's window is in front", self.play('press("a.go")'))
        self.assertIn("another program's window is in front", self.play('key("J")'))
        self.assertEqual([one for one in made.sent if one[0] != "move"], [])

    def test_what_moves_away_under_the_pointer_is_looked_for_again(self):
        made = self.machine(control("a.go"))
        made.on[("move", 1140, 615)] = lambda: made.after(.1, lambda: made.put(control("a.go", (500, 300, 80, 30)), control("a.trap")))
        self.assertIsNone(self.play('press("a.go")'))
        self.assertEqual(made.clicked, [(540, 315)])

    def test_a_program_that_hangs_is_not_pressed_by_its_old_list(self):
        made = self.machine(control("a.go"))
        made.slow = .5
        self.assertIn("does not stand still", self.play('press("a.go")'))
        self.assertEqual(made.sent, [])

    def test_half_a_list_or_another_form_ends_the_walk(self):
        made = self.machine(control("a.go"))
        whole = made.listing.read_text(encoding="utf-8")
        for text, why in ((whole[:-20], "no whole one"), (whole.replace(walk.FORMAT, "magic600-places-2"), "another form"), ("[]", "another form")):
            made.listing.write_text(text, encoding="utf-8")
            self.assertIn(why, self.play('press("a.go")'))
        self.assertEqual(made.sent, [])

    def test_a_step_that_was_not_made_is_never_a_success(self):
        self.machine(control("a.go"))
        self.assertIn("steps that were never made: line 4 see", self.play('press("a.go")\nif False:\n    see("a.go")'))
        self.assertIn("steps that were never made: line 3 see", self.play('return\nsee("a.go")'))
        self.assertIn("never made", self.play('a = [see(one) for one in ()]'))
        for hides in ("try:\n    see('a.none')\nexcept BaseException:\n    pass", "try:\n    see('a.none')\nfinally:\n    return"):
            self.assertIn("there is no such control", self.play(hides), hides)
        self.assertIn("there is no such control", self.play("try:\n    see('a.none')\nexcept BaseException:\n    see('a.go')"))
        self.assertIn("broke off", self.play("see('a.go')\nraise SystemExit(0)"))
        self.assertIn("TypeError", self.play("see('a.go', 1, 2, 3)"))
        self.assertIn("nothing stands as shut", self.play("see('a.go', shut=True)"))
        for hidden in ("do = press\ndo('a.go')", "press = print\npress('a.go')"):
            with self.assertRaises(walk.Fault, msg=hidden):
                self.play(hidden)

    def test_a_program_that_ends_by_itself_or_with_a_fault_is_no_success(self):
        made = self.machine(control("a.go"))
        made.after(.5, lambda: setattr(made, "code", 0))
        self.assertIn("has ended by itself", self.play("press('a.go')\nsee('a.go')\nsee('a.none')"))
        made = self.machine(control("a.go"))
        made.on["close"] = lambda: made.after(.2, lambda: setattr(made, "code", 5))
        self.assertIn("exit code 5", self.play("close()"))
        made = self.machine(control("a.go"))
        made.on["close"] = lambda: made.put(control("questionSheet.Close"))
        self.assertIn("has not ended in 20 s", self.play("close()"))
        made = self.machine(control("a.go"))
        made.on["close"] = lambda: made.put(control("questionSheet.Close"))
        made.on[("button", "left", False)] = lambda: made.after(.2, lambda: setattr(made, "code", 0))
        self.assertIsNone(self.play("close('questionSheet.Close')"))
        made = self.machine(control("a.go"))
        self.assertIn("closed already", self.play("close()\nsee('a.go')"))

    def test_a_person_ends_the_walk_at_once_and_nothing_stays_down(self):
        made = self.machine(control("a.go"))
        made.on[("key", "Ctrl", True)] = lambda: setattr(made, "touched", True)
        self.assertIn("a person touched the machine", self.play("try:\n    key('Ctrl+Z')\nexcept BaseException:\n    pass\npress('a.go')"))
        self.assertEqual(made.sent, [("key", "Ctrl", True), ("key", "Ctrl", False)])
        made = self.machine(control("a.go"))
        made.on[("move", 1140, 615)] = lambda: made.after(.1, lambda: setattr(made, "at", (5, 5)))
        self.assertIn("moved the pointer", self.play("press('a.go')"))
        self.assertEqual(made.clicked, [])

    def test_what_is_seen_read_and_gone(self):
        made = self.machine(control("locks.layer.Pieces", **{"is": "open"}), control("steps.says", kind="text", words="Nothing yet"), control("bar.query", kind="field", focused=False))
        made.after(1, lambda: made.put(control("locks.layer.Pieces", **{"is": "closed"}), control("steps.says", words="Pieces is closed"), control("bar.query", kind="field", focused=True)))
        self.assertIsNone(self.play('see("locks.layer.Pieces", closed=False)\nsee("locks.layer.Pieces", closed=True)\nwords("steps.says", "Pieces")\nwrite("a b")\ngone("steps.loose")'))
        self.assertEqual([one[1] for one in made.sent if one[2]], [ord("a"), ord(" "), ord("b")])
        self.assertIn("not open=True", self.play('see("locks.layer.Pieces", open=True)'))
        self.assertIn("not closed=False", self.play('see("steps.says", closed=False)'), "what has no lock counts as open")
        self.assertIn("do not stand in it", self.play('words("steps.says", "Ring")'))
        self.assertIn("it is still there", self.play('gone("steps.says")'))
        # What is about to come is not gone.
        made.after(.15, lambda: made.put(control("steps.loose"), control("steps.says")))
        self.assertIn("it is still there", self.play('gone("steps.loose", within=1)'))
        made.put(control("bar.query", kind="field"))
        self.assertIn("no field has the keys", self.play('write("a")'))

    def test_the_time_of_a_walk_ends_it(self):
        made = self.machine(control("a.go"))
        self.assertIn("the walk's time is over", self.play("press('a.go')\n" * 30, limit=10))
        self.assertLess(made.now, 10.1)

    def test_the_program_gets_the_list_and_never_a_units_variable(self):
        given = walk.variables(Path("w"), Path("e"), Path("p"), Path("b"), Path("l"), "id", {"M600_CORE_DLL": "core"}, "overlay", "runtime")
        self.assertEqual((given[walk.VARIABLE], given["M600_CHROME"]), ("l", "1"))
        self.assertFalse({"M600_UNIT", "M600_EVIDENCE", "M600_PRACTICE"} & set(given))
        source = (ROOT / "tools/looklab/app/Chrome/Model/SeenControls.cs").read_text(encoding="utf-8")
        self.assertIn(f'Variable = "{walk.VARIABLE}"', source)
        self.assertIn(f'Format = "{walk.FORMAT}"', source)

    def test_nothing_is_played_while_nobody_watches(self):
        ended = []
        with self.assertRaises(walk.Fault):
            walk.Watcher([sys.executable, "-c", "print('no')"], lambda: ended.append(1))
        self.assertEqual(ended, [])
        # The watching process ends, whatever for: the program is ended from there, while the player sleeps.
        watcher = walk.Watcher([sys.executable, "-c", "import time; print('watching', flush=True); time.sleep(.2); raise SystemExit(3)"], lambda: ended.append(1))
        self.assertTrue(watcher.touched.wait(20))
        for _ in range(200):
            if ended:
                break
            time.sleep(.01)
        self.assertEqual(ended, [1])
        watcher = walk.Watcher([sys.executable, "-c", "import time; print('watching', flush=True); time.sleep(60)"], lambda: ended.append(2))
        watcher.stop()
        time.sleep(.1)
        self.assertEqual((ended, watcher.touched.is_set()), ([1], False))


class TheWalks(unittest.TestCase):
    def test_every_walk_reads_and_names_places_by_words_alone(self):
        paths = sorted((ROOT / "renderer/shell/walks").glob("*.py"))
        self.assertIn("short.py", [path.name for path in paths])
        for path in paths:
            given, steps, _ = walk.read(path)
            self.assertLessEqual(given["LIMIT"], 90, path.name)
            self.assertRegex(given["STATE"], r"\AM\d+\Z")
            tree = ast.parse(path.read_text(encoding="utf-8"))
            calls = [node for node in ast.walk(tree) if isinstance(node, ast.Call)]
            self.assertEqual(len(calls), len(steps), "a walk does nothing but steps")
            for call in calls:
                for value in [*call.args, *(one.value for one in call.keywords)]:
                    self.assertIsInstance(value, ast.Constant, f"{path.name}, line {call.lineno}")
                    self.assertIsInstance(value.value, (str, bool), f"{path.name}, line {call.lineno}: no pixels")
                if call.func.id == "key":
                    self.assertTrue(set(call.args[0].value.split("+")) <= set(walk.window.SCAN), call.args[0].value)


if __name__ == "__main__":
    unittest.main()
