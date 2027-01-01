"""Stage 3's catalogue player, lane A (S3-05): it says what happened, and it cannot be talked into green.

Headless. The player is the cargo target `stage3_catalogue` in renderer/bridge/host, over the real host and the fake render
core. The tests here give it made entries in a copy of the catalogue: a planted wrong outcome turns the run red, an entry
without a stated outcome is told and never judged, and an entry that hangs, panics or kills its process gets its own line and
takes no other with it. The whole catalogue is a command of its own (docs/progress/1.0/stage3-player.md); a pass here says
nothing about the entries that it does not play. tests/test_stage3_scenarios.py holds the player's two files to the catalogue."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "renderer" / "bridge"
CATALOGUE = ROOT / "docs" / "progress" / "1.0" / "stage3-scenarios.json"
SAMPLES = ROOT / "tools" / "stage3" / "sample_arguments.json"
# For all of it. The build is most of it on a runner.
TIME_LIMIT_SECONDS = 2000


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def scenario(name: str, command: str, expect: str = "completes", **more) -> dict:
    """An entry of the standard context, as the catalogue has them."""
    return {"id": f"standard/{name}", "context": "standard", "command": command, "expect": expect, **more}


class Player(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cargo = shutil.which("cargo")
        if cargo is None:
            raise AssertionError("cargo is not on PATH, so the player was not tested")
        cls.end = time.monotonic() + TIME_LIMIT_SECONDS
        # Cargo reads .cargo/config.toml from the directory it runs in, so the build starts in the crate.
        build = [cargo, "test", "--locked", "--offline", "-p", "c600-shell-host", "--test", "stage3_catalogue", "--no-run"]
        built = subprocess.run([*build, "--message-format", "json"], cwd=CRATE, stdout=subprocess.PIPE, encoding="utf-8",
                               timeout=TIME_LIMIT_SECONDS)
        if built.returncode != 0:
            raise AssertionError(f"the player does not build: cargo exited with {built.returncode}")
        messages = [json.loads(line) for line in built.stdout.splitlines() if line.startswith("{")]
        cls.program = next(m["executable"] for m in messages
                           if m.get("executable") and m.get("target", {}).get("name") == "stage3_catalogue")

    def play(self, *, commands=(), rows=(), reads=(), findings=(), left_out=(), not_shown=(), parts=2, limit=60, change=None,
             samples=None):
        """Plays made entries in a copy of the catalogue: the exit code, the lines by id and what was printed. `samples` changes
        a copy of the arguments."""
        catalogue = load(CATALOGUE)
        catalogue |= {"command_scenarios": list(commands), "row_scenarios": list(rows), "read_scenarios": list(reads)}
        if change:
            change(catalogue)
        name = f"test-{os.getpid()}"
        out = ROOT / "work" / "stage3" / name
        with tempfile.TemporaryDirectory() as folder:
            files = {"CATALOGUE": catalogue, "FINDINGS": {"findings": list(findings), "left_out": list(left_out),
                                                            "not_shown": list(not_shown)}}
            if samples:
                files["SAMPLES"] = load(SAMPLES)
                samples(files["SAMPLES"])
            env = {key: value for key, value in os.environ.items() if not key.startswith("C600_STAGE3_")}
            for part, content in files.items():
                path = Path(folder, f"{part.lower()}.json")
                path.write_text(json.dumps(content), encoding="utf-8")
                env[f"C600_STAGE3_{part}"] = str(path)
            env |= {"C600_STAGE3_ROUND": name, "C600_STAGE3_ENTRIES": ",", "C600_STAGE3_BUILD": "made",
                    "C600_STAGE3_PARTS": str(parts), "C600_STAGE3_LIMIT": str(limit)}
            try:
                run = subprocess.run([self.program, "the_catalogue", "--nocapture"], env=env, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT, encoding="utf-8", timeout=self.end - time.monotonic())
                lines = [json.loads(line) for line in (out / "results.jsonl").read_text(encoding="utf-8").splitlines()]
            finally:
                shutil.rmtree(out, ignore_errors=True)
        for line in lines:
            self.assertEqual(set(line), {"id", "lane", "build", "result", "reason"})
            self.assertEqual((line["lane"], line["build"]), ("A", "made"))
            self.assertTrue(line["reason"], line["id"])
        entries = [entry["id"] for entry in (*commands, *rows, *reads)]
        self.assertEqual([line["id"] for line in lines], entries, "one line for each entry, in the catalogue's order")
        return run.returncode, {line["id"]: line for line in lines}, run.stdout

    UNDO = scenario("session.undo", "session.undo", terminal="committed")
    # The same command with an outcome that is not so.
    PLANTED = scenario("planted", "session.undo", expect="refused", codes=["KN5:stale.token_used"])

    def test_a_planted_outcome_turns_the_run_red(self):
        def plant(catalogue):
            catalogue["row_checks"]["form"]["codes"] = ["KN5:stale.token_used"]
            catalogue["read_checks"]["argument"]["codes"] = ["KN5:stale.token_used"]

        code, lines, printed = self.play(
            commands=[
                self.UNDO,
                self.PLANTED,
                scenario("seen", "session.undo", expect="unstated"),
                scenario("no-value", "target.frame.set", terminal="completed(workspace)"),
            ],
            rows=[{"id": "session.undo#form", "command": "session.undo", "check": "form"},
                  {"id": "session.undo#held-key-once", "command": "session.undo", "check": "held-key-once"}],
            reads=[{"id": "structure.compare#argument", "read": "structure.compare", "check": "argument"},
                   {"id": "structure.compare#served", "read": "structure.compare", "check": "served"}],
            change=plant)
        self.assertNotEqual(code, 0)
        self.assertEqual({name: line["result"] for name, line in lines.items()}, {
            "standard/session.undo": "as stated",
            "standard/planted": "not as stated",
            "standard/seen": "seen",
            "standard/no-value": "not played",
            "session.undo#form": "not as stated",
            "session.undo#held-key-once": "as stated",
            "structure.compare#argument": "not as stated",
            "structure.compare#served": "as stated",
        }, printed)
        self.assertIn("committed", lines["standard/seen"]["reason"])
        self.assertIn("no value for ExactFrameRef", lines["standard/no-value"]["reason"])
        self.assertIn("3 entries are not as known", printed)
        self.assertIn("not played 1: no value for ExactFrameRef", printed)

    def test_what_nothing_shows_is_never_as_stated(self):
        def row(name, check):
            return {"id": f"{name}#{check}", "command": name, "check": check}

        code, lines, printed = self.play(
            commands=[
                scenario("query", "file.log.check", terminal="completed(query)"),
                scenario("not-a-file", "file.log.check", terminal="completed(file)"),
                scenario("not-a-preview", "operation.check", terminal="completed(preview_ready)"),
                scenario("file", "file.log.export", terminal="completed(file)"),
                scenario("not-a-query", "file.log.export", terminal="completed(query)"),
                # Its job gives nothing, so nobody can tell whether a view came of it.
                scenario("view", "filter.open", terminal="completed(view_published)"),
                scenario("not-a-workspace", "filter.open", terminal="completed(workspace)"),
            ],
            # The first row's only receipt is `accepted`, so the check has nothing to look at.
            rows=[row("macro.select", "undo-none"), row("macro.select", "slot-map-kept"), row("file.log.export", "undo-none")])
        self.assertNotEqual(code, 0)
        self.assertEqual({name: line["result"] for name, line in lines.items()}, {
            "standard/query": "as stated",
            "standard/not-a-file": "not as stated",
            "standard/not-a-preview": "not as stated",
            "standard/file": "as stated",
            "standard/not-a-query": "not as stated",
            "standard/view": "not shown",
            "standard/not-a-workspace": "not as stated",
            "macro.select#undo-none": "not shown",
            "macro.select#slot-map-kept": "not shown",
            "file.log.export#undo-none": "as stated",
        }, printed)
        self.assertIn("7 entries are not as known", printed)
        self.assertIn("#undo-none: 1 not shown", printed)
        self.assertIn("not shown: macro.select#undo-none: the row does not come to its end here: accepted", printed)

    def test_an_entry_is_left_out_only_for_a_reason_that_holds(self):
        entry = scenario("session.undo", "session.undo", terminal="committed")

        def carried(says):
            return lambda samples: samples["carried"].update({"session.undo": {"by": "window", "says": says}})

        # The reason says that the host does not have the row, and it has it.
        code, lines, printed = self.play(commands=[entry], samples=carried("lane B: no answer (KN5:input.row_not_built)"))
        self.assertNotEqual(code, 0)
        self.assertEqual(lines[entry["id"]]["result"], "not as stated", printed)
        self.assertIn("the palette has the row as available, yet: lane B", printed)
        # A reason without a code stands only for the entries that it is stated for.
        code, lines, printed = self.play(commands=[entry], samples=carried("lane B"))
        self.assertNotEqual(code, 0)
        self.assertEqual(lines[entry["id"]]["result"], "not played", printed)
        self.assertIn("standard/session.undo: not played, and nobody states why: lane B", printed)
        known = {"id": "L1", "shows": "lane B", "entries": {"standard": ["session.undo"]}}
        code, _, printed = self.play(commands=[entry], left_out=[known], samples=carried("lane B"))
        self.assertEqual(code, 0, printed)
        code, _, printed = self.play(commands=[entry], left_out=[known])
        self.assertNotEqual(code, 0)
        self.assertIn("standard/session.undo: as stated now, so it leaves L1", printed)

    def test_a_check_that_shows_nothing_any_more_turns_the_run_red(self):
        silent = {"id": "macro.select#undo-none", "command": "macro.select", "check": "undo-none"}
        shown = {"id": "file.log.export#undo-none", "command": "file.log.export", "check": "undo-none"}

        def known(shows, *rows):
            return [{"id": "S1", "shows": shows, "entries": {"#undo-none": [row["command"] for row in rows]}}]

        code, lines, printed = self.play(rows=[silent, shown])
        self.assertNotEqual(code, 0)
        self.assertEqual([line["result"] for line in lines.values()], ["not shown", "as stated"], printed)
        self.assertIn("macro.select#undo-none: not shown, and nobody states why: the row does not come to its end", printed)
        code, _, printed = self.play(rows=[silent, shown], not_shown=known("does not come to its end here: accepted", silent))
        self.assertEqual(code, 0, printed)
        code, _, printed = self.play(rows=[silent, shown], not_shown=known("other words", silent, shown))
        self.assertNotEqual(code, 0)
        self.assertIn("macro.select#undo-none: not shown, but not as S1 has it", printed)
        self.assertIn("file.log.export#undo-none: as stated now, so it leaves S1", printed)

    def test_a_script_gets_the_reads_that_the_samples_give_it(self):
        served = [{"id": f"{read}#served", "read": read, "check": "served"} for read in ("structure.compare", "classify")]

        def swap(samples):
            samples["reads"]["Full"]["structure.compare"]["shipped"] = True
            del samples["reads"]["jumbling"]["classify"]["shipped"]

        code, lines, printed = self.play(reads=served, samples=swap)
        self.assertNotEqual(code, 0)
        self.assertIn("stated that only a program that ships gets it", lines["structure.compare#served"]["reason"], printed)
        self.assertIn("stated that every script gets it", lines["classify#served"]["reason"], printed)

    def test_the_judge_takes_no_made_end_for_another(self):
        run = subprocess.run([self.program, "planted::"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8",
                             timeout=self.end - time.monotonic())
        self.assertEqual(run.returncode, 0, run.stdout)
        self.assertRegex(run.stdout, r"test result: ok\. [1-9]")

    def test_an_entry_that_breaks_takes_no_other_with_it(self):
        broken = [scenario(f"made.{how}", f"made.{how}", terminal="committed") for how in ("hang", "panic", "abort")]
        between = [scenario(f"undo-{n}", "session.undo", terminal="committed") for n in range(4)]
        # One part, so that each has to live with what the one before it left.
        commands = [between[0], broken[0], between[1], broken[1], between[2], broken[2], between[3],
                    scenario("made.unstated", "made.panic", expect="unstated")]
        code, lines, printed = self.play(commands=commands, parts=1, limit=20)
        self.assertNotEqual(code, 0)
        for entry in between:
            self.assertEqual(lines[entry["id"]]["result"], "as stated", printed)
        for entry, why in zip(broken, ("HANG: ", "PANIC: a made entry panics", "CRASH: ")):
            self.assertEqual(lines[entry["id"]]["result"], "not as stated", printed)
            self.assertTrue(lines[entry["id"]]["reason"].startswith(why), lines[entry["id"]])
        self.assertEqual(lines["standard/made.unstated"]["result"], "seen", printed)

    def test_a_finding_covers_its_own_entries_and_no_more(self):
        def finding(name, shows, entry):
            return {"id": name, "shows": shows, "entries": {"standard": [entry["id"].partition("/")[2]]}}

        known = finding("K1", "stated refused; committed", self.PLANTED)
        code, _, printed = self.play(commands=[self.UNDO, self.PLANTED], findings=[known])
        self.assertEqual(code, 0, printed)
        self.assertIn("known K1: 1\n", printed)
        code, _, printed = self.play(commands=[self.UNDO, self.PLANTED],
                                     findings=[finding("K1", "other words", self.PLANTED), finding("K2", "x", self.UNDO)])
        self.assertNotEqual(code, 0)
        self.assertIn("standard/planted: not as stated, but not as K1 has it", printed)
        self.assertIn("standard/session.undo: as stated now, so it leaves K2", printed)


if __name__ == "__main__":
    unittest.main()
