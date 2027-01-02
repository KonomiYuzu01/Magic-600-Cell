"""One switch, two meanings (K2, package "one start").

`--d02` starts a run that is watched: it reads a sample, plays a script and keeps its window behind the owner's. The solver's
two starts, `--solve` and `--session DIR`, show the same surfaces on the live solve, and nothing of a sample.
renderer/shell/start-surfaces.json holds both: which start is which, and a verdict on every place that asks the switch. The
rule itself (D02/ShellStart.cs) and the rows are run in LookLab (tools/looklab/tests/K2StartTests.cs). No window is opened here.
"""
from __future__ import annotations

import importlib.util
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
PROJECT = SHELL / "project"
CHROME = ROOT / "tools" / "looklab" / "app"
TABLE = SHELL / "start-surfaces.json"
# What asks which start this is: the switch and its two halves, and the variables themselves.
ASKS = re.compile(r"\bShellJumble\.(?:On|Watched|Solving)\b|(?<![\w.])(?:On|Watched|Solving)\b|"
                  r"\"M600_(?:D02(?:_\w+)?|MEASURED|SAMPLE|CHROME|UNIT|STYLE)\"")
# In the solver's start: on, and it reads the solve or the window's own; on, and it reads the look file; not there; only a
# watched start's; only with sample mode's data; the rule itself.
VERDICTS = {"live", "look", "left out", "watched", "sample", "rule"}


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def code(path: Path) -> list[str]:
    """The lines without their comments."""
    return [re.sub(r"(?<![:\"])//.*$", "", line) for line in text(path).splitlines()]


def uses() -> list[tuple[str, str]]:
    """Every line that asks which start this is, by file, with the line of code after it, which says what it asks for. `On`
    alone counts only in the classes that define it."""
    found = []
    for folder in (PROJECT, CHROME / "Live"):
        for path in sorted(folder.rglob("*.cs")):
            if {"obj", "bin", ".godot"} & set(path.relative_to(folder).parts):
                continue
            own = path.name in ("ShellJumble.cs", "ShellStart.cs")
            lines = [line.strip() for line in code(path)]
            for at, line in enumerate(lines):
                if any(own or not match.group().isalpha() for match in ASKS.finditer(line)):
                    then = next((after for after in lines[at + 1:] if after not in ("", "{")), "")
                    found.append((path.relative_to(ROOT).as_posix(), line + " " + then))
    return found


def unknown(found: list[tuple[str, str]], table: dict) -> tuple[list, list]:
    """The uses without a verdict, and the verdicts whose place is gone. A verdict answers for `times` lines."""
    left = {(name, entry["at"]): entry.get("times", 1) for name, entries in table.items() for entry in entries}
    new = []
    for name, line in found:
        at = next((key for key, times in left.items() if key[0] == name and times > 0 and key[1] in line), None)
        if at is None:
            new.append((name, line))
        else:
            left[at] -= 1
    return new, [key for key, times in left.items() if times > 0]


class Starts(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.table = json.loads(text(TABLE)) if TABLE.is_file() else {"starts": [], "uses": {}}
        sys.path.insert(0, str(SHELL))
        spec = importlib.util.spec_from_file_location("k2_start_launch", SHELL / "launch.py")
        cls.launch = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.launch)

    def environment(self, **options):
        with tempfile.TemporaryDirectory() as folder:
            # Whatever the caller's own shell has set, a start has its own variables alone.
            stray = {"M600_D02": "1", "M600_D02_STATE": "x", "M600_D02_SCRIPT": "x", "M600_SAMPLE": "1", "M600_MEASURED": "1", "M600_UNIT": "1"}
            build = Path(folder) / "build"
            return self.launch.environment({"identity": "b" * 64}, build, Path(folder) / "run", "r", False, base=stray, **options)

    OPTIONS = {
        "--solve": {"frame": True, "no_session": True},
        "--session DIR": {"frame": True, "solve": Path("solve")},
        "(none)": {},
        "--frame": {"frame": True},
        "--frame --sample": {"frame": True, "sample": True},
        "--cold-start": {"cold_start": True},
        "--lx4": {"lx4": Path("lx4")},
        "--frame --d02": {"frame": True, "d02": {}},
        "--frame --d02 --d02-state": {"frame": True, "d02": {"M600_D02_STATE": "wj-ia-300", "M600_D02_FOREGROUND": "4242"}},
        "--solve --d02": {"frame": True, "no_session": True, "d02": {}},
    }

    def test_every_start_is_named_with_the_variables_it_gives(self):
        names = ("M600_CHROME", "M600_D02", "M600_MEASURED", "M600_SAMPLE", "M600_UNIT")
        self.assertEqual([start["start"] for start in self.table["starts"]], list(self.OPTIONS))
        for start in self.table["starts"]:
            given = self.environment(**self.OPTIONS[start["start"]])
            self.assertEqual({name: given[name] for name in names if name in given}, start["variables"], start["start"])
            asked = sorted(name for name in given if name.startswith("M600_D02_"))
            self.assertEqual(asked, start.get("asks", []), start["start"])
            self.assertFalse(start["watched"] and start["solving"], start["start"])
            # Only the solver's starts gain the surfaces, and only --d02 is watched.
            self.assertEqual(start["solving"], start["start"] in ("--solve", "--session DIR"), start["start"])
            self.assertEqual(start["watched"], "--d02" in start["start"], start["start"])
            # Only a start that names no session, and is neither measured nor watched, opens the last solve (SessionLifecycle.Step).
            plain = not start["watched"] and not {"M600_SESSION_DIR", "M600_MEASURED", "M600_PRACTICE"} & set(given)
            self.assertEqual((plain, start.get("last", False)), (start["start"] == "--solve",) * 2, start["start"])

    def test_unit_start_sets_unit_and_solving_variables(self):
        names = ("M600_CHROME", "M600_D02", "M600_MEASURED", "M600_SAMPLE", "M600_UNIT")
        given = self.environment(frame=True, solve=Path("solve"), unit=True)
        self.assertEqual({name: given[name] for name in names if name in given}, {"M600_CHROME": "1", "M600_UNIT": "1"})

    def test_a_start_leaves_the_style_that_the_person_asked_for(self):
        # M600_STYLE is the person's, as a theme would be: no start sets it or takes it away, and the window refuses it in a unit.
        self.assertNotIn("M600_STYLE", self.launch.SHELL_VARIABLES)
        asked = "".join(code(PROJECT / "ShellChrome.cs")).split("StyleOn.Asked(")[1].split(";")[0]
        self.assertLess(asked.index('"M600_STYLE"'), asked.index('"M600_UNIT"'))

    def test_every_use_of_the_switch_has_a_verdict(self):
        new, gone = unknown(uses(), self.table["uses"])
        self.assertEqual(new, [], "what does this do in the solver's start? Say it in renderer/shell/start-surfaces.json")
        self.assertEqual(gone, [], "renderer/shell/start-surfaces.json names places that are gone")
        for name, entries in self.table["uses"].items():
            for entry in entries:
                self.assertIn(entry["verdict"], VERDICTS, (name, entry["at"]))
                self.assertTrue(entry["what"], (name, entry["at"]))

    def test_a_use_without_a_verdict_is_found(self):
        # The reader itself: a new use of the switch, of a half of it or of its variables is unknown to the table.
        name = "renderer/shell/project/ShellChrome.cs"
        for line in ("if (ShellJumble.On) frame.Something();", "x = ShellJumble.Watched ? a : b;",
                     'if (System.Environment.GetEnvironmentVariable("M600_D02") == "1") return;'):
            new, _ = unknown([*uses(), (name, line)], self.table["uses"])
            self.assertIn((name, line), new)
            self.assertIsNotNone(ASKS.search(line))


class NeverInASolve(unittest.TestCase):
    """What the sources must say so that a live solve shows nothing of a sample. What the rows do is run in LookLab."""

    @classmethod
    def setUpClass(cls):
        cls.jumble = "\n".join(code(PROJECT / "D02" / "ShellJumble.cs"))
        cls.window = "\n".join(code(PROJECT / "D02" / "D02Window.cs"))
        cls.chrome = "\n".join(code(PROJECT / "ShellChrome.cs"))

    def body(self, source, start, end="\n    }"):
        at = source.index(start)
        return source[at:source.index(end, at)]

    def test_the_samples_are_read_through_one_gate(self):
        switch = self.jumble[:self.jumble.index("internal sealed partial class D02Driver")]
        gate = "private static bool Sampled(string path) => Watched && File.Exists(path);"
        self.assertIn(gate, switch)
        self.assertEqual(switch.count("File.Exists("), 1, "a sample file is read past the gate")
        # Whoever reads a file reads it from the design folder, through the gate, or while the samples load.
        # K2 P7: the ring sheet and the meeting caps are the model's own, read in a solve only for the model that the host names.
        model = self.body(switch, "private static T? OfModel<T>(")
        self.assertIn("ModelFiles.Fits(file, File.ReadAllText(Path.Combine(assets, \"manifest.json\")), Live.Model) ? read(file) : null;", model)
        self.assertEqual(sorted(re.findall(r"Solving \? OfModel\(path, ref (\w+), (\w+)\.Read\)", switch)), [("_meets", "MeetingCaps"), ("_sheet", "CapLayout")])
        for line in switch.replace(model, "").splitlines():
            if "File.ReadAllText(" in line and "Sampled(path)" not in line:
                self.assertRegex(line, r"Path\.Combine\((folder|folder, id), \"(jumble-words|command-rows-d02|command-labels|keymap|states|state)\.json\"\)")
        attach = self.body(switch, "public static void Attach(")
        watched = attach[attach.index("if (!Watched)"):]
        self.assertLess(watched.index("return;"), watched.index("LoadSamples();"))
        self.assertLess(watched.index("return;"), watched.index('"D02Chip"'))
        self.assertLess(watched.index("return;"), watched.index('"D02BindChip"'))
        self.assertLess(watched.index("return;"), watched.index("new D02Driver("))

    def test_the_solvers_window_is_an_ordinary_one(self):
        for start in ("public static void Settle()", "public static void Watch()"):
            body = self.body(self.window, start)
            self.assertLess(body.index("if (!ShellJumble.Watched)"), body.index("Own()"), start)
        # Nobody else hands the foreground back or places the window. The practice copy's window comes forward at the solver's
        # press: one import and one call.
        for path in sorted(PROJECT.rglob("*.cs")):
            if path.name not in ("D02Window.cs", "ShellJumble.cs") and not {"obj", "bin", ".godot"} & set(path.parts):
                own = [line for line in code(path) if path.name == "PracticeWindow.cs" and "SetForegroundWindow(" in line]
                self.assertIn(len(own), (0, 2), path.name)
                for line in code(path):
                    if line not in own:
                        self.assertNotRegex(line, r"SetForegroundWindow|D02Window\.(?!Settle\(\);)", path.name)

    def test_the_picks_are_watched_in_both_starts(self):
        # A second click on the same piece is seen by a node that looks every frame: the driver's work in a watched start.
        self.assertIn("parent.AddChild(new PickWatch(observePicks));", self.body(self.jumble, "public static void Attach("))

    def test_a_row_of_the_samples_is_asked_for_before_anyone_answers(self):
        reasons = self.body(self.chrome, "string? Unavailable(string command, string? argument) => command switch", "\n        };")
        owner, left, session = (reasons.index(part) for part in (
            "ShellAdapters.Owner(command, argument)", "_ when ShellJumble.Solving && SampleRows.Has(command) => NotHere,",
            "_ when SessionRow(command)"))
        self.assertLess(owner, left)
        self.assertLess(left, session)


if __name__ == "__main__":
    unittest.main()
