"""ADR-D03's device sitting runner: tools/perf/d03/rows.json against the framework, and sitting.py's phases.

Headless: no test starts a product window, a GPU device, PresentMon or a build. The runner's children are fakes, and
each sitting's folder is a fresh temporary checkout stand-in."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import contextlib
import io
import json
import shutil
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "perf" / "d03"))
import make_rows  # noqa: E402
import sitting  # noqa: E402

ROWS = json.loads((ROOT / "tools" / "perf" / "d03" / "rows.json").read_text(encoding="utf-8"))


def norm(text: str) -> str:
    return " ".join(text.split())


class Process:
    """A finished child: it writes its lines to the stdout it was given and exits with `code`."""

    def __init__(self, command, code=0, lines=(), make=None):
        self.args, self.returncode, self.pid = command, code, 4242
        self.lines, self.make = list(lines), make

    def start(self, stdout):
        if self.make:
            self.make()
        if hasattr(stdout, "write"):
            stdout.write("".join(line + "\n" for line in self.lines))
            stdout.flush()
        return self

    def wait(self, timeout=None):
        return self.returncode

    def poll(self):
        return self.returncode


class Children:
    """A fake Popen: `answer(command)` gives (code, lines, make) for each child."""

    def __init__(self, answer):
        self.answer, self.commands = answer, []

    def __call__(self, command, cwd=None, stdout=None, stderr=None, **options):
        self.commands.append([str(part) for part in command])
        code, lines, make = self.answer([str(part) for part in command])
        return Process(command, code, lines, make).start(stdout)


def args(**given):
    base = {"only": None, "resume": None, "build": None, "dry_run": False, "rehearse": False,
            "skip_build_check": True, "quiet_limit": 30, "seed": 11}
    base.update(given)
    return SimpleNamespace(**base)


class Checkout:
    """A temporary stand-in for the checkout: the palette's files and one product build."""

    def __enter__(self):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        for name in sitting.PALETTE:
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, self.root / name)
        (self.root / "renderer" / "shell").mkdir(parents=True)
        shutil.copytree(ROOT / "renderer" / "shell" / "d02_scripts", self.root / "renderer" / "shell" / "d02_scripts")
        self.build = self.root / "work" / "build" / "c9-product" / "20261210T000000Z"
        self.build.mkdir(parents=True)
        (self.build / "product.json").write_text(json.dumps({"identity": "id-1", "head": "a" * 40, "dirty": False}),
                                                 encoding="utf-8")
        return self

    def __exit__(self, *exc):
        self.folder.cleanup()

    def sitting(self, given, inputs=(), answer=None, rows=None, run=None, now=None):
        said: list[str] = []
        feed = iter(inputs)

        def ask(prompt):
            said.append(prompt)
            try:
                return next(feed)
            except StopIteration:
                raise EOFError() from None

        children = Children(answer or (lambda command: (0, [], None)))
        quiet = run or (lambda command, **options: SimpleNamespace(returncode=0, stdout="{}"))
        record = sitting.Sitting(given, root=self.root, rows=json.loads(json.dumps(rows or ROWS)), ask=ask,
                                 say=said.append, popen=children, run=quiet, sleep=lambda s: None, now=now,
                                 python="python")
        return record, said, children


class RowsTest(unittest.TestCase):
    def test_rows_json_is_current(self):
        self.assertEqual((ROOT / "tools" / "perf" / "d03" / "rows.json").read_text(encoding="utf-8"),
                         make_rows.expected(), "run python -B tools/perf/d03/make_rows.py")

    def test_rows_match_the_framework(self):
        framework = make_rows.parse((ROOT / make_rows.FRAMEWORK).read_text(encoding="utf-8"))
        self.assertEqual([row["row"] for row in framework], list(range(1, 85)))
        self.assertEqual(len(ROWS["rows"]), 84)
        for want, got in zip(framework, ROWS["rows"]):
            self.assertEqual(got["row"], want["row"])
            self.assertEqual(got["text"], want["text"], f"row {want['row']}")
            self.assertEqual(got["from"], want["from"], f"row {want['row']}")
            self.assertEqual(got["source"], "GS" if want["row"] <= 11 else "12.6")
            if got["source"] == "GS":
                self.assertEqual(got["mark"], want["mark"])

    def test_parts_cover_the_row_and_have_one_kind(self):
        for row in ROWS["rows"]:
            self.assertEqual(norm(" ".join(part["text"] for part in row["parts"])), norm(row["text"]), row["row"])
            kinds = []
            for part in row["parts"]:
                self.assertIn(part["kind"], make_rows.KINDS)
                kinds += [part["kind"]] if part["kind"] not in kinds else []
                for window in part.get("windows", []):
                    self.assertIn(window, ROWS["windows"])
                for script in part.get("scripts", []):
                    self.assertTrue((ROOT / make_rows.SCRIPTS / f"{script['name']}.json").is_file(), script)
                if part["kind"] == "missing":
                    self.assertTrue(part["missing"])
                if part["kind"] == "gate":
                    self.assertEqual(part["gate"]["method"], make_rows.GATE_METHOD)
            self.assertEqual(row["kind"], "+".join(kinds))

    def test_the_kinds_the_brief_names(self):
        kind = {row["row"]: row["kind"] for row in ROWS["rows"]}
        self.assertEqual(kind[1], "missing")
        self.assertFalse((ROOT / make_rows.SCRIPTS / "d03-a-history.json").exists())
        self.assertEqual(kind[2], "hand")
        self.assertEqual(kind[11], "gate")
        self.assertEqual(kind[13], "hand+gate")
        self.assertEqual(kind[24], "gate")
        self.assertEqual(kind[44], "scripted+hand")
        self.assertEqual(kind[46], "scripted+hand")
        gates = {f"{row['row']}.{part['id']}": part["gate"] for row in ROWS["rows"] for part in row["parts"]
                 if part["kind"] == "gate"}
        self.assertEqual({key: gate["gate_d02_row"] for key, gate in gates.items()},
                         {"11.1": "D11", "13.2": "D13", "24.1": "D24"})
        sys.path.insert(0, str(ROOT / "renderer" / "shell"))
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
        import gate_d02  # noqa: E402
        import presentmon_gate  # noqa: E402
        for gate in gates.values():
            self.assertEqual(gate["presentmon_row"], gate["gate_d02_row"])
            self.assertEqual(gate_d02.ROWS[gate["gate_d02_row"]]["sitting"], "D03")
            self.assertIn(gate["presentmon_row"], presentmon_gate.ROWS)
            self.assertNotIn("missing", gate)
        named = {row["row"] for row in ROWS["rows"] if "`d03-" in row["text"]}
        scripted = {row["row"] for row in ROWS["rows"] if any(p["kind"] == "scripted" for p in row["parts"])}
        # 1 names a script that is not there; 77 names the glance scripts as pictures to look at; 35 names D02 scripts.
        self.assertEqual(named - {1, 77}, scripted - {35})

    def test_every_hand_part_needs_input_or_look(self):
        needs = {}
        for row in ROWS["rows"]:
            for part in row["parts"]:
                if part["kind"] == "hand":
                    self.assertIn(part["needs"], ("input", "look"), (row["row"], part["id"]))
                    needs[f"{row['row']}.{part['id']}"] = part["needs"]
                else:
                    self.assertNotIn("needs", part, (row["row"], part["id"]))
        self.assertEqual({key for key, need in needs.items() if need == "look"}, make_rows.LOOK)
        # The brief's own input cases: the keyboard-only row 2, the cold start's timing (23), the radial drag editor
        # (21), Esc (16).
        for key in ("2.1", "23.1", "21.1", "16.1"):
            self.assertEqual(needs[key], "input", key)
        self.assertEqual(set(ROWS["needs"]), {"input", "look", "owner", "moved_to"})
        self.assertIn("9 December 2026", ROWS["needs"]["owner"])

    def test_d02_scenes(self):
        d02 = ROWS["d02_r5"]
        self.assertEqual([scene["scene"] for scene in d02["scenes"]], ["G4", "G5", "G6", "G7", "G10", "G11"])
        self.assertEqual({left["r5_row"] for left in d02["left_out"]}, {4, 5})
        for scene in d02["scenes"]:
            self.assertEqual(scene["kind"], "gate", scene)
            self.assertTrue(scene["sweeps"])
        self.assertTrue(next(s for s in d02["scenes"] if s["scene"] == "G7")["turns"])

    def test_a_scene_without_its_workload_is_missing(self):
        script = {"steps": [{"command": "view.preset.global.hopf_rings"},
                            {"repeat": {"steps": [{"wait_ms": 250}]}}]}
        problems = make_rows.scene_workload({"sweeps": False, "turns": False}, script, True)
        self.assertEqual(len(problems), 2)
        hidden = {"steps": [{"command": "filter.apply"}, {"repeat": {"steps": [{"chord": "K"}]}}]}
        self.assertEqual(make_rows.scene_workload({"sweeps": True, "turns": False}, hidden, False),
                         ["a step filters or hides pieces: not full detail"])
        routes = {"G4": {"script": "gate-g5", "state": "deep-2", "panes": 2, "sweeps": False, "turns": False,
                         "views": "still"}}
        scenes = make_rows.d02_scenes(routes)
        self.assertEqual(scenes[0]["kind"], "missing")
        self.assertIn("swept", scenes[0]["missing"])
        self.assertEqual(scenes[1]["kind"], "missing")  # no route row G5S in this table


class HelpersTest(unittest.TestCase):
    def test_parse_answer(self):
        self.assertEqual(sitting.parse_answer("p"), ("pass", ""))
        self.assertEqual(sitting.parse_answer("f  the bar overlaps "), ("fail", "the bar overlaps"))
        self.assertEqual(sitting.parse_answer("note Ctrl+B suits"), ("note", "Ctrl+B suits"))
        self.assertEqual(sitting.parse_answer("q"), ("quit", ""))
        self.assertEqual(sitting.parse_answer("please"), (None, ""))
        self.assertEqual(sitting.parse_answer(""), (None, ""))

    def test_combine(self):
        self.assertEqual(sitting.combine(["pass", "note"]), "note")
        self.assertEqual(sitting.combine(["pass", "fail", "missing"]), "fail")
        self.assertEqual(sitting.combine(["pass", "not run"]), "not run")
        self.assertEqual(sitting.combine([]), "not run")

    def test_draw(self):
        commands = sitting.palette(ROOT)
        ids = [command["id"] for command in commands]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertIn("session.new", ids)
        self.assertIn(sitting.HIGH_CONTRAST, ids)
        first, again = sitting.draw(commands, 5), sitting.draw(commands, 5)
        self.assertEqual(first, again)
        self.assertEqual(len({c["id"] for c in first}), 10)
        self.assertNotIn(sitting.HIGH_CONTRAST, {c["id"] for c in first})

    def test_scripts_once_each(self):
        items = sitting.scripted_items(ROWS)
        keys = [item["key"] for item in items]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertIn("nu-band@nu-c0", keys)
        self.assertEqual(len(keys), 20)

    def test_walk_order(self):
        items = sitting.hand_items(ROWS)
        order = sitting.walk_order(ROWS, items)
        self.assertEqual([window for window, _ in order], list(ROWS["windows"]) + [None])
        self.assertEqual(order[0][1][0]["row"], 23)  # the cold start, shown before the first window opens
        self.assertEqual(sum(len(group) for _, group in order), len(items))
        windows_of_14 = [item["window"] for item in items if item["row"] == 14]
        self.assertEqual(windows_of_14, ["sample-1280", "sample-1600", "sample-1920"])
        self.assertEqual(len({item["key"] for item in items}), len(items))


class SittingTest(unittest.TestCase):
    def test_dry_run_creates_and_starts_nothing(self):
        with Checkout() as checkout:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = sitting.main(["--dry-run", "--skip-build-check", "--seed", "3"], root=checkout.root,
                                    rows=json.loads(json.dumps(ROWS)), popen=self.fail_popen, ask=self.fail_ask,
                                    python="python")
            text = out.getvalue()
            self.assertEqual(code, 0)
            self.assertFalse((checkout.root / "work" / "d03-sitting").exists())
            self.assertIn("renderer/shell/d02_run.py --script d03-b-preview", text)
            self.assertIn("renderer/shell/launch.py --out", text)
            self.assertIn("--frame --d02 --puzzle jumble-on --resolution 1280x720", text)
            self.assertIn("[gate row 11 D11] python -B renderer/shell/gate_d02.py --row D11 --foreground", text)
            self.assertIn("[gate row 24 D24 run 3] python -B tools/perf/d02/presentmon_run.py run --row D24 --runs 1",
                          text)
            self.assertIn("presentmon_gate.py --row D13", text)
            self.assertNotIn("missing: rows.json names no gate_d02.py row", text)
            self.assertIn("(28 answers) are not walked: moved to K2 wiring round 1 (owner, 9 December 2026)", text)
            self.assertIn("presentmon_run.py run --row G7T --runs 1", text)
            self.assertIn("[PresentMon dry run] python -B tools/perf/d02/presentmon_run.py run --row G5S --short-trace "
                          "--runs 1 --state wj-ia-300", text)
            self.assertLess(text.index("[PresentMon dry run]"), text.index("[start] the owner's start"))
            self.assertLess(text.index("[start] the owner's start"), text.index("[gate row 11 D11]"))
            self.assertIn("R5 row 4 is left out", text)
            self.assertNotIn(str(checkout.root), text)

    def fail_popen(self, *a, **k):
        raise AssertionError("a dry run started a child")

    def fail_ask(self, *a, **k):
        raise AssertionError("a dry run asked the owner")

    def test_scripted_phase_records_each_script(self):
        def answer(command):
            if "d02_run.py" in " ".join(command):
                name = command[command.index("--script") + 1]
                code = 1 if name == "d03-c-marks" else 0
                word = "FAIL" if code else "PASS"
                return code, [f"M600_D02_RUN_{word} script={name} steps=3 mismatches={code}"], None
            return 0, [], None

        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="scripted"), answer=answer)
            run.start()
            run.check_build()
            run.run_scripted()
            scripts = run.answers["scripts"]
            self.assertEqual(len(scripts), 20)
            self.assertEqual(scripts["d03-c-marks"]["result"], "fail")
            self.assertEqual(scripts["nu-band@nu-c0"]["state"], "nu-c0")
            nu_band = next(c for c in children.commands if "nu-band" in c)
            self.assertEqual(nu_band[nu_band.index("--state") + 1], "nu-c0")
            record = run.summary()
            rows = {row["row"]: row for row in record["rows"]}
            self.assertEqual(rows[7]["result"], "fail")
            self.assertEqual(rows[3]["result"], "pass")
            self.assertEqual(rows[10]["result"], "not run")  # its hand part is not answered
            self.assertEqual(rows[1]["result"], "missing")
            self.assertEqual(rows[11]["result"], "not run")  # its gate row is not run in this phase

    def test_walkthrough_saves_each_answer_and_resumes(self):
        with Checkout() as checkout:
            first = ["", "p", "n ten commands reached in 4 min", "s", "f the label is cut", "q"]
            run, said, children = checkout.sitting(args(only="hand"), inputs=first)
            run.start()
            run.check_build()
            with self.assertRaises(sitting.Stopped):
                run.walkthrough()
            saved = json.loads((run.folder / "answers.json").read_text(encoding="utf-8"))
            self.assertEqual(saved["hand"]["23.1@sample"]["result"], "pass")
            self.assertEqual(saved["hand"]["2.1@sample"]["note"], "ten commands reached in 4 min")
            self.assertEqual(saved["hand"]["10.2@sample"]["result"], "skip")
            self.assertEqual(saved["hand"]["12.1@sample"]["result"], "fail")
            self.assertEqual(len(saved["draw"]["commands"]), 10)
            self.assertTrue(any("launch.py" in " ".join(c) and "--sample" in c for c in children.commands))
            stamp = run.stamp
            items = sitting.hand_items(ROWS, "input")
            left = len([i for i in items if i["key"] not in ("23.1@sample", "2.1@sample", "12.1@sample")])
            again, said2, _ = checkout.sitting(args(only="hand", resume=stamp), inputs=["p"] * left)
            again.start()
            again.check_build()
            again.walkthrough()
            self.assertTrue(any("Row 10 (GS; part 2 of 2" in line for line in said2))  # the skip is asked again
            self.assertFalse(any(line.startswith("--- Row 23 ") for line in said2))
            self.assertEqual(again.answers["draw"], saved["draw"])
            record = again.write_summary()
            rows = {row["row"]: row["result"] for row in record["rows"]}
            self.assertEqual(rows[12], "fail")
            self.assertEqual(rows[2], "note")
            self.assertEqual(rows[50], "pass")
            self.assertEqual(rows[3], "not run")
            self.assertTrue((again.folder / "summary.md").is_file())
            self.assertNotIn(str(checkout.root), (again.folder / "summary.md").read_text(encoding="utf-8"))

    @staticmethod
    def quiet_after(busy):
        """The quiet check's fake: `busy` answers "not quiet" (exit 5), then quiet."""
        calls = []

        def run(command, **options):
            calls.append(command)
            if len(calls) <= busy:
                return SimpleNamespace(returncode=5, stdout='{"reasons": ["owner input"]}')
            return SimpleNamespace(returncode=0, stdout="{}")
        return run

    @staticmethod
    def dry_answer(captured=True):
        """presentmon_run.py's dry run (--short-trace): a valid run scored insufficient, a run with no capture, or
        (None) a refusal before any run."""
        if captured is None:
            return 1, ["presentmon_run: check: 1 problem(s)"], None
        if captured:
            return 3, ["D02_PM_RUN row=G5S run=1/1 folder=run-1",
                       "D02_PM_GATE row=G5S runs=1/1 fps_avg=60.0 p99_ms=16.9 vram_gb=0.3 verdict=insufficient"], None
        return 4, ["D02_PM_RUN row=G5S run=1/1 folder=run-1",
                   "D02_PM_GATE row=G5S runs=0/1 fps_avg=none p99_ms=none vram_gb=0.3 verdict=invalid"], None

    @classmethod
    def pm_answer(cls, failing=(), captured=True, check=0):
        """Fake children for the gate and PresentMon runs; the PresentMon rows in `failing` are not met (exit 3), the
        dry run captures a valid trace unless `captured` is false, and presentmon_run.py check exits `check`."""
        def answer(command):
            script = command[2]
            if script.endswith("gate_d02.py"):
                row = command[command.index("--row") + 1]
                return 0, [f"D02_GATE row={row} panes=3 fps_avg=60.0 p99_ms=16.7 vram_gb=0.3 pass=true"], None
            if script.endswith("presentmon_run.py") and command[3] == "check":
                return check, [], None
            if script.endswith("presentmon_run.py") and "--short-trace" in command:
                return cls.dry_answer(captured)
            if script.endswith("presentmon_run.py") and command[3] == "run":
                root = Path(command[command.index("--out-root") + 1])
                row = command[command.index("--row") + 1]
                return 0, [f"D02_PM_RUN row={row} run=1/1 folder=run-1"], \
                    lambda: (root / f"{row.lower()}-1" / "run-1").mkdir(parents=True)
            if script.endswith("presentmon_gate.py"):
                row = command[command.index("--row") + 1]
                code = 3 if row in failing else 0
                verdict = "not-met" if code else "met"
                return code, [f"D02_PM_GATE row={row} runs=3/3 fps_avg=60.0 p99_ms=16.9 vram_gb=0.3 "
                              f"verdict={verdict}"], None
            if script.endswith("d02_run.py"):
                name = command[command.index("--script") + 1]
                return 0, [f"M600_D02_RUN_PASS script={name} steps=3 mismatches=0"], None
            return 0, [], None
        return answer

    def test_the_d03_gate_rows_run_gate_d02_then_three_cold_runs(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = []
        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="gate"), inputs=["y", "y", ""],
                                                   answer=self.pm_answer(failing=("D24",)), rows=rows,
                                                   run=self.quiet_after(1))
            run.start()
            run.check_build()
            run.run_gates()
            gate_runs = [c for c in children.commands if c[2].endswith("gate_d02.py")]
            self.assertEqual([c[c.index("--row") + 1] for c in gate_runs], ["D11", "D13", "D24"])
            self.assertTrue(all("--foreground" in c for c in gate_runs))
            cold = [c for c in children.commands if c[2].endswith("presentmon_run.py") and c[3] == "run"
                    and "--short-trace" not in c]
            self.assertEqual([c[c.index("--row") + 1] for c in cold], ["D11"] * 3 + ["D13"] * 3 + ["D24"] * 3)
            self.assertTrue(all("--declare" in c and "--foreground" in c for c in cold))
            # While the owner is at the machine: the declarations, then the dry run, then the owner's start (Enter).
            prompts = [line for line in said if line.endswith("[y/n] ") or "Press Enter" in line]
            self.assertTrue(prompts[0].startswith("Is the GPU's overclock off") and "Press Enter" in prompts[-1])
            dry = next(c for c in children.commands if "--short-trace" in c)
            self.assertLess(children.commands.index(dry), children.commands.index(gate_runs[0]))
            self.assertEqual(dry[3:11], ["run", "--row", "G5S", "--short-trace", "--runs", "1", "--state",
                                         "wj-ia-300"])
            self.assertIn("overclock=off", dry)
            self.assertLess(said.index(prompts[1]), said.index(next(line for line in said if "PresentMon check passed"
                                                                    in line)))
            self.assertEqual(run.answers["pm_dry"]["result"], "pass")
            # Then gate_d02.py's three runs, then PresentMon's check, then its cold runs.
            check = next(i for i, c in enumerate(children.commands) if c[2].endswith("presentmon_run.py")
                         and c[3] == "check")
            self.assertEqual(children.commands[check][3:], ["check", "--row", "D11", "--row", "D13", "--row", "D24"])
            self.assertLess(children.commands.index(gate_runs[-1]), check)
            self.assertLess(check, children.commands.index(cold[0]))
            self.assertTrue(any("Waiting up to" in line for line in said))
            gates = run.answers["gates"]
            self.assertEqual(gates["11.1"]["result"], "pass")
            self.assertEqual(gates["11.1"]["pm"]["result"], "pass")
            self.assertEqual(len(gates["11.1"]["pm"]["runs"]), 3)
            self.assertEqual(gates["24.1"]["result"], "pass")
            self.assertEqual(gates["24.1"]["pm"]["result"], "fail")
            self.assertEqual(run.answers["declared"], ["overclock=off", "frame_generation=false"])
            record = run.summary()
            rows_out = {row["row"]: row for row in record["rows"]}
            self.assertEqual(rows_out[11]["result"], "pass")
            self.assertEqual(rows_out[24]["result"], "fail")  # gate_d02.py passed; the PresentMon row did not
            self.assertTrue(any("PresentMon D24" in note for note in rows_out[24]["parts"][0]["notes"]))
            self.assertEqual((rows_out[13]["parts"][1]["kind"], rows_out[13]["parts"][1]["result"]), ("gate", "pass"))
            self.assertEqual([row["row"] for row in record["missing"]], [1])
            again, said2, children2 = checkout.sitting(args(only="gate", resume=run.stamp), rows=rows,
                                                       answer=self.pm_answer(), run=self.quiet_after(0))
            again.start()
            again.check_build()
            again.run_gates()
            self.assertEqual(children2.commands, [])  # every part's runs are recorded: nothing runs again

    def test_unanswered_declarations_stop_the_sitting_before_any_run(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = []
        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="gate"), inputs=[""], answer=self.pm_answer(),
                                                   rows=rows, run=self.quiet_after(0))
            run.start()
            run.check_build()
            with self.assertRaises(sitting.Stopped):  # the declarations are asked first and not answered
                run.run_gates()
            self.assertEqual(children.commands, [])
            self.assertFalse(any("Press Enter" in line for line in said))

    def test_a_gate_part_whose_presentmon_runs_are_not_recorded_resumes_with_them(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = []
        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="gate"), inputs=["y", "y", ""],
                                                   answer=self.pm_answer(check=1), rows=rows, run=self.quiet_after(0))
            run.start()
            run.check_build()
            run.run_gates()  # presentmon_run.py check finds a missing prerequisite after gate_d02.py's runs
            self.assertEqual(len([c for c in children.commands if c[2].endswith("gate_d02.py")]), 3)
            self.assertEqual({g["pm"]["result"] for g in run.answers["gates"].values()}, {"not run"})
            again, said2, children2 = checkout.sitting(args(only="gate", resume=run.stamp), inputs=[""],
                                                       rows=rows, answer=self.pm_answer(), run=self.quiet_after(0))
            again.start()
            again.check_build()
            again.run_gates()
            self.assertFalse(any(c[2].endswith("gate_d02.py") for c in children2.commands))
            self.assertFalse(any("--short-trace" in c for c in children2.commands))  # its dry run passed before
            self.assertFalse(any(line.endswith("[y/n] ") for line in said2))  # the declarations are kept
            self.assertEqual(len([c for c in children2.commands if c[3:4] == ["run"]]), 9)
            self.assertEqual({key: g["pm"]["result"] for key, g in again.answers["gates"].items()},
                             {"11.1": "pass", "13.2": "pass", "24.1": "pass"})

    def test_a_dry_run_without_a_capture_skips_the_presentmon_runs_and_says_so_first(self):
        rows = json.loads(json.dumps(ROWS))
        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="gate"), inputs=["y", "y", ""],
                                                   answer=self.pm_answer(captured=False), rows=rows,
                                                   run=self.quiet_after(0))
            run.start()
            run.check_build()
            run.run_gates()
            failed = next(i for i, line in enumerate(said) if "PresentMon check FAILED" in line)
            self.assertLess(failed, next(i for i, line in enumerate(said) if "Press Enter" in line))
            self.assertIn("runs=0/1", said[failed])
            self.assertEqual(len([c for c in children.commands if c[2].endswith("gate_d02.py")]), 3)
            self.assertFalse(any(c[3:4] == ["run"] and "--short-trace" not in c for c in children.commands))
            gates = run.answers["gates"]
            self.assertEqual({g["pm"]["result"] for g in gates.values()}, {"not run"})
            self.assertTrue(all("dry run did not capture" in g["pm"]["note"] for g in gates.values()))
            self.assertEqual(run.answers["pm_dry"]["result"], "fail")
            self.assertIn("pm-dry/dry-run.log", run.answers["pm_dry"]["log"])
            self.assertIn("PresentMon dry run, never evidence: fail", sitting.markdown(run.summary()))
            run.run_d02()  # the D02 scenes use the same route: not run, with the same note, and nothing asked again
            self.assertEqual({r["result"] for r in run.answers["d02_r5"].values() if r["result"] != "missing"},
                             {"not run"})
            self.assertEqual(len([line for line in said if "Press Enter" in line]), 1)
            self.assertEqual(len([c for c in children.commands if "--short-trace" in c]), 1)

    def test_a_dry_run_refused_before_scoring_names_that_cause(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = []
        with Checkout() as checkout:
            run, said, _ = checkout.sitting(args(only="gate"), inputs=["y", "y", ""],
                                            answer=self.pm_answer(captured=None), rows=rows, run=self.quiet_after(0))
            run.start()
            run.check_build()
            run.run_gates()
            self.assertIn("stopped (exit 1) before it scored a run", run.answers["pm_dry"]["note"])
            self.assertTrue(any("PresentMon check FAILED (exit 1)" in line for line in said))
            self.assertEqual({g["pm"]["result"] for g in run.answers["gates"].values()}, {"not run"})

    def test_a_gate_part_naming_an_unknown_row_is_refused(self):
        rows = json.loads(json.dumps(ROWS))
        rows["rows"][10]["parts"][0]["gate"]["presentmon_row"] = "Z9"
        with Checkout() as checkout:
            run, _, _ = checkout.sitting(args(only="gate"), rows=rows)
            with self.assertRaises(sitting.Refused):
                run.runnable_gates()

    @staticmethod
    def looks():
        return {(row["row"], part["id"]) for row in ROWS["rows"] for part in row["parts"]
                if part["kind"] == "hand" and part["needs"] == "look"}

    @staticmethod
    def shown_parts(said):
        """The (row, part) of every part the walk showed, from its "--- Row" headers."""
        shown = []
        for line in said:
            if not line.startswith("--- Row "):
                continue
            number = int(line.split()[2])
            row = next(row for row in ROWS["rows"] if row["row"] == number)
            where = line.split("; ")[1]
            shown.append((number, int(where.split()[1]) if where.startswith("part ") else row["parts"][0]["id"]))
        return shown

    def test_the_default_run_never_prompts_for_a_look_part(self):
        prompts = []

        def ask(prompt):
            prompts.append(prompt)
            return "y" if prompt.startswith("Is ") else "p"

        with Checkout() as checkout:
            said = []
            code = sitting.main(["--skip-build-check", "--seed", "3", "--quiet-limit", "0"], root=checkout.root,
                                rows=json.loads(json.dumps(ROWS)), ask=ask, say=said.append,
                                popen=Children(self.pm_answer()), run=self.quiet_after(0), sleep=lambda s: None,
                                python="python")
            self.assertEqual(code, 0)
            folder = next((checkout.root / "work" / "d03-sitting").iterdir())
            answers = json.loads((folder / "answers.json").read_text(encoding="utf-8"))
            inputs = {item["key"] for item in sitting.hand_items(ROWS, "input")}
            looks = {item["key"] for item in sitting.hand_items(ROWS, "look")}
            self.assertEqual(len(looks), 28)
            self.assertEqual(set(answers["hand"]), inputs)
            self.assertFalse(set(answers["hand"]) & looks)
            shown = self.shown_parts(said)
            self.assertEqual(len(shown), len(inputs))
            self.assertFalse(set(shown) & self.looks(), "the default run showed a look part")
            self.assertEqual(len([p for p in prompts if p.startswith("Row ")]), len(inputs))
            self.assertTrue(any("The 26 hand parts that need look (28 answers) are not walked" in line for line in said))
            summary = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
            moved = {(part["row"], part["part"]) for part in summary["moved"]["parts"]}
            self.assertEqual(moved, self.looks())
            self.assertEqual(summary["moved"]["heading"], "moved to K2 wiring round 1 (owner, 9 December 2026)")
            self.assertEqual([row["row"] for row in summary["missing"]], [1])
            for row in summary["rows"]:
                for part in row["parts"]:
                    if (row["row"], part["id"]) in moved:
                        self.assertEqual(part["result"], "moved", (row["row"], part["id"]))
                    else:
                        self.assertNotEqual(part["result"], "moved", (row["row"], part["id"]))
            self.assertNotIn("not run", {row["result"] for row in summary["rows"]})
            text = (folder / "summary.md").read_text(encoding="utf-8")
            self.assertIn("## Moved to K2 wiring round 1 (owner, 9 December 2026)", text)
            self.assertNotIn(str(checkout.root), text)

    def test_only_hand_and_hand_input_walk_the_input_parts_and_hand_look_the_look_parts(self):
        self.assertEqual(sitting.parser().parse_args(["--only", "hand-look"]).only, "hand-look")
        self.assertEqual(sitting.HAND_NEEDS, {"hand": "input", "hand-input": "input", "hand-look": "look"})
        for only, needs in (("hand", "input"), ("hand-input", "input"), ("hand-look", "look")):
            with Checkout() as checkout:
                said = []
                code = sitting.main(["--only", only, "--skip-build-check", "--seed", "3"], root=checkout.root,
                                    rows=json.loads(json.dumps(ROWS)), ask=lambda prompt: "p", say=said.append,
                                    popen=Children(lambda c: (0, [], None)), python="python")
                self.assertEqual(code, 0, only)
                folder = next((checkout.root / "work" / "d03-sitting").iterdir())
                answers = json.loads((folder / "answers.json").read_text(encoding="utf-8"))
                self.assertEqual(set(answers["hand"]), {item["key"] for item in sitting.hand_items(ROWS, needs)})
                shown = set(self.shown_parts(said))
                self.assertEqual(bool(shown & self.looks()), needs == "look", only)
                summary = json.loads((folder / "summary.json").read_text(encoding="utf-8"))
                results = {(row["row"], part["id"]): part["result"] for row in summary["rows"] for part in row["parts"]}
                for key in self.looks():
                    self.assertEqual(results[key], "pass" if needs == "look" else "moved", (only, key))
                self.assertEqual(summary["moved"]["parts"] == [], needs == "look", only)

    def test_d02_scenes_run_three_cold_runs_and_score(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = rows["d02_r5"]["scenes"][:2]

        def answer(command):
            if command[2].endswith("presentmon_run.py") and "--short-trace" in command:
                return self.dry_answer()
            if command[2].endswith("presentmon_run.py") and command[3] == "run":
                root = Path(command[command.index("--out-root") + 1])
                row = command[command.index("--row") + 1]
                code = 6 if row == "G5S" and root.name == "cold-2" else 0
                return code, [f"D02_PM_RUN row={row} run=1/1 folder=run-1"], \
                    lambda: (root / f"{row.lower()}-1" / "run-1").mkdir(parents=True)
            if command[2].endswith("presentmon_gate.py"):
                return 0, ["D02_PM_GATE row=G4 runs=3/3 fps_avg=60.0 p99_ms=16.9 vram_gb=0.3 verdict=met"], None
            return 0, [], None

        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="d02-r5"), inputs=["y", "y", ""], answer=answer,
                                                   rows=rows)
            run.start()
            run.check_build()
            run.run_d02()
            records = run.answers["d02_r5"]
            self.assertEqual(records["G4"]["result"], "pass")
            self.assertEqual(len(records["G4"]["runs"]), 3)
            self.assertEqual(run.answers["declared"], ["overclock=off", "frame_generation=false"])
            score = next(c for c in children.commands if c[2].endswith("presentmon_gate.py"))
            self.assertEqual(len([part for part in score if part.endswith("run-1")]), 3)
            self.assertEqual(len(records["G5"]["runs"]), 2)  # stopped at the GPU driver event of its second run
            self.assertIn("GPU driver event", records["G5"]["note"])
            runs = [c for c in children.commands if len(c) > 3 and c[3] == "run"]
            self.assertTrue(all("--declare" in c and "--foreground" in c for c in runs))
            summary = run.summary()["d02_r5"]
            self.assertEqual([s["result"] for s in summary["scenes"]], ["pass", "pass"])

    def test_build_check_refuses_another_head_and_finds_heads_build(self):
        class Checked(sitting.Sitting):
            head, dirty = "a" * 40, ""

            def git(self, *arguments):
                return self.head if arguments[0] == "rev-parse" else self.dirty

            def verify(self, build):
                return self.record_of(build)

        with Checkout() as checkout:
            stamps = iter(range(10, 60))

            def make(**changes):
                moment = sitting.dt.datetime(2026, 12, 10, 9, 0, next(stamps), tzinfo=sitting.dt.timezone.utc)
                run = Checked(args(skip_build_check=False, only="hand"), root=checkout.root,
                              rows=json.loads(json.dumps(ROWS)), ask=lambda p: "", say=lambda t: None,
                              popen=Children(lambda c: (0, [], None)), python="python", now=lambda: moment)
                for key, value in changes.items():
                    setattr(run, key, value)
                run.start()
                return run

            run = make()
            run.check_build()
            self.assertEqual(run.answers["build"]["identity"], "id-1")
            self.assertEqual(run.answers["build"]["folder"], "work/build/c9-product/20261210T000000Z")
            with self.assertRaises(sitting.Refused):
                make(dirty=" M renderer/shell/launch.py").check_build()
            other = make(head="b" * 40)
            built = []
            other.run_logged = lambda command, log, cap: (built.append(command) or 1, 0.0, [])
            with self.assertRaises(sitting.Refused):
                other.check_build()
            self.assertTrue(built and built[0][2] == sitting.BUILD_PRODUCT)


class RehearsalWorkflowTest(unittest.TestCase):
    """.github/workflows/d03-sitting-rehearsal.yml: on request only, no secret, no upload, pinned actions."""

    def test_the_rehearsal_runs_on_request_only_and_uploads_nothing(self):
        import re
        text = (ROOT / ".github" / "workflows" / "d03-sitting-rehearsal.yml").read_text(encoding="utf-8")
        triggers = text[text.index("\non:\n"):text.index("\npermissions:")]
        self.assertIn("workflow_dispatch:", triggers)
        for other in ("pull_request", "push:", "schedule:", "workflow_run", "workflow_call", "inputs:"):
            self.assertNotIn(other, triggers)
        self.assertIn("permissions:\n  contents: read\n", text)
        self.assertNotIn("secrets.", text)
        self.assertNotIn("self-hosted", text)
        self.assertNotIn("upload-artifact", text)
        self.assertEqual(set(re.findall(r"runs-on: (\S+)", text)), {"windows-2025"})
        uses = re.findall(r"uses: (\S+)", text)
        self.assertEqual(uses, ["actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"])
        self.assertIn("persist-credentials: false", text)
        self.assertLess(text.index("-Phase prepare"), text.index("-Phase setup -AsSystem"))
        self.assertLess(text.index("-Phase setup -AsSystem"), text.index("sitting.ps1 -Rehearse"))
        for row in ("D11", "D24", "D13"):
            self.assertIn(row, text)
        # The gate rows and the PresentMon runs go through the chrome-lane wrapper, never straight to the tools, and
        # PresentMon is the pinned version of tools/toolchain.lock.json, from winget as the owner installed it.
        self.assertIn("rehearse_gate.py gate --row $row --foreground", text)
        self.assertIn("rehearse_gate.py pm run --row $row --runs 1 --short-trace", text)
        self.assertNotIn("renderer\\shell\\gate_d02.py --row", text)
        lock = json.loads((ROOT / "tools" / "toolchain.lock.json").read_text(encoding="utf-8"))
        presentmon = next(entry for entry in lock["tools"] if entry["id"] == "presentmon")
        self.assertIn(f"winget install --id {presentmon['winget_id']} --exact --version {presentmon['version']} "
                      "--scope machine --architecture x64 --source winget", text)


class RehearseGateTest(unittest.TestCase):
    """tools/cloud/windows/rehearse_gate.py: the gate tools in-process on the chrome lane, nvidia-smi stood in for."""

    def setUp(self):
        import importlib.util
        path = ROOT / "tools" / "cloud" / "windows" / "rehearse_gate.py"
        spec = importlib.util.spec_from_file_location("rehearse_gate_under_test", path)
        self.wrapper = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.wrapper)

    def test_it_runs_only_on_a_github_hosted_runner(self):
        from unittest import mock
        for environ in ({}, {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "self-hosted"}):
            with self.subTest(environ=environ), mock.patch.dict("os.environ", environ, clear=True), \
                    contextlib.redirect_stdout(io.StringIO()) as said:
                self.assertEqual(self.wrapper.main(["gate", "--row", "D11"]), 2)
            self.assertIn("only on a GitHub-hosted runner", said.getvalue())
        hosted = {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted"}
        with mock.patch.dict("os.environ", hosted, clear=True), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(self.wrapper.main(["other"]), 2)

    def test_the_chrome_lane_swaps_the_renderer_and_keeps_the_call_shape(self):
        started = {}

        def real_main(arguments, popen=None, out_stream=print, machine=None):
            popen(["godot.exe", "--rendering-driver", "d3d12", "--path", "project"], cwd="project",
                  env={"M600_D02": "1"}, startupinfo="no activation")
            return 0
        launch = SimpleNamespace(main=real_main)
        self.wrapper.chrome_lane(launch)

        def gated(args, cwd, env, **options):
            started.update(args=args, cwd=cwd, env=env, options=options)
        self.assertEqual(launch.main(["--d02"], popen=gated, out_stream=print, machine="fake"), 0)
        self.assertEqual(started["args"], ["godot.exe", "--rendering-driver", "opengl3", "--rendering-method",
                                           "gl_compatibility", "--path", "project"])
        self.assertEqual((started["cwd"], started["env"], started["options"]),
                         ("project", {"M600_D02": "1"}, {"startupinfo": "no activation"}))

    def test_nvidia_smi_is_stood_in_for_and_says_so(self):
        from unittest import mock
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
        try:
            import gate_conditions
        finally:
            sys.path.remove(str(ROOT / "tools" / "perf" / "d02"))
        kept = {name: getattr(gate_conditions, name) for name in ("nvidia_smi", "driver", "ClockLog")}
        with mock.patch.multiple(gate_conditions, **kept):
            self.wrapper.stand_in_nvidia_smi(gate_conditions)
            smi = gate_conditions.nvidia_smi()
            self.assertEqual(smi, self.wrapper.STAND_IN_SMI)
            self.assertIn("stand-in", gate_conditions.driver(smi)["gpus"][0]["name"])
            with tempfile.TemporaryDirectory() as folder:
                clock = gate_conditions.ClockLog(smi, Path(folder) / "clocks.csv",
                                                 popen=lambda *a, **k: self.fail("a clock log was started"))
                self.assertFalse(clock.start())
                clock.stop()
                self.assertIn("no clock log was started", clock.error)
        for name, value in kept.items():
            self.assertIs(getattr(gate_conditions, name), value)


if __name__ == "__main__":
    unittest.main()
