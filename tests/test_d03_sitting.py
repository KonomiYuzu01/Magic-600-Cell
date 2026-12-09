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
        named = {row["row"] for row in ROWS["rows"] if "`d03-" in row["text"]}
        scripted = {row["row"] for row in ROWS["rows"] if any(p["kind"] == "scripted" for p in row["parts"])}
        # 1 names a script that is not there; 77 names the glance scripts as pictures to look at; 35 names D02 scripts.
        self.assertEqual(named - {1, 77}, scripted - {35})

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
            self.assertIn("[gate row 11] missing", text)
            self.assertIn("presentmon_run.py run --row G7T --runs 1", text)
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
            self.assertEqual(rows[11]["result"], "missing")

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
            items = sitting.hand_items(ROWS)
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

    def test_a_gate_part_with_a_gate_row_runs_after_the_quiet_wait(self):
        rows = json.loads(json.dumps(ROWS))
        rows["rows"][10]["parts"][0]["gate"]["gate_d02_row"] = "G9"
        rows["d02_r5"]["scenes"] = []
        quiet = iter([SimpleNamespace(returncode=5, stdout='{"reasons": ["owner input"]}'),
                      SimpleNamespace(returncode=0, stdout="{}")])

        def answer(command):
            return (0, ["D02_GATE row=G9 panes=2 fps_avg=60.0 p99_ms=16.7 vram_gb=0.3 pass=true"], None)

        with Checkout() as checkout:
            run, said, children = checkout.sitting(args(only="gate"), inputs=[""], answer=answer, rows=rows,
                                                   run=lambda command, **o: next(quiet))
            run.start()
            run.check_build()
            run.run_gates()
            gates = run.answers["gates"]
            self.assertEqual(gates["11.1"]["result"], "pass")
            self.assertEqual(gates["24.1"]["result"], "missing")
            self.assertIn("--foreground", children.commands[-1])
            self.assertTrue(any("Waiting up to" in line for line in said))

    def test_d02_scenes_run_three_cold_runs_and_score(self):
        rows = json.loads(json.dumps(ROWS))
        rows["d02_r5"]["scenes"] = rows["d02_r5"]["scenes"][:2]

        def answer(command):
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
            run, said, children = checkout.sitting(args(only="d02-r5"), inputs=["", "y", "y"], answer=answer,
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


if __name__ == "__main__":
    unittest.main()
