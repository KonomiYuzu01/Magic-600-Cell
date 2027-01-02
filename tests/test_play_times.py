"""The reader of the times of the plays (tools/looklab/play_times.py): what is not as smooth as the page is never told as smooth."""
from __future__ import annotations

import contextlib
import importlib.util
import io
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("play_times", ROOT / "tools/looklab/play_times.py")
play_times = importlib.util.module_from_spec(SPEC)
sys.dont_write_bytecode = True
SPEC.loader.exec_module(play_times)
HEAD = "turn\tplay\tstyle\tevent\tpicture\tparts\tshown_qpc\tframe_ms\tsince_ms\tstands_ms\tcollections\tstate"


class PlayTimesTests(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def file(self, name: str, lines: list[str], head: str = HEAD) -> str:
        (self.root / name).write_text("\n".join([head, *lines]) + "\n", encoding="utf-8")
        return str(self.root / name)

    def program(self, times: list[float], play: str = "graphite/scenes/commit.json", *more: str) -> str:
        return self.file("program.tsv", [f"{at // 100}\t{play}\tgraphite\tCommitted\t{at}\t2\t1\t{time}\t1\t1\t{int(time > 25)}\truns" for at, time in enumerate(times)] + list(more))

    def page(self, times: list[float], play: str = "play.commit") -> str:
        return self.file("page.tsv", [f"{play}\t{time}" for time in times], "play\tframe_ms")

    def run_it(self, *files: str) -> tuple[int, str]:
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            code = play_times.main(list(files))
        return code, said.getvalue()

    def test_longest_and_99th_percentile(self) -> None:
        code, said = self.run_it(self.program([8.0] * 197 + [20.0, 21.0, 30.0]))
        self.assertEqual((code, said.splitlines()[1].split()), (0, ["commit", "2", "0", "200", "8.0", "20.0", "30.0", "0", "1"]))

    def test_beside_the_page(self) -> None:
        even = [8.3] * 200
        self.assertEqual(self.run_it(self.program([10.2] * 200), self.page(even))[0], 0)
        for times, why in (([10.4] * 200, "worse: 99th, longest"), (even[:-1] + [10.4], "worse: longest"), (even[:-1] + [33.4], "over 33.3")):
            code, said = self.run_it(self.program(times), self.page(even))
            self.assertEqual((code, why in said), (1, True), said)
        # A page that is slow itself excuses no picture over the bar.
        self.assertEqual(self.run_it(self.program([33.4] * 200), self.page([40.0] * 200))[0], 1)

    def test_what_was_not_played_or_not_kept_is_told(self) -> None:
        code, said = self.run_it(self.program([8.0] * 9, "graphite/scenes/back.json"), self.page([8.0] * 9))
        self.assertEqual((code, "did not play it" in said, "no such play" in said), (1, True, True), said)
        self.assertEqual(self.run_it(self.program([8.0] * 9, "stop.turn", "# 4 pictures found no room"))[0], 1)
        self.assertEqual(self.run_it(self.file("empty.tsv", []))[0], 1)
        with self.assertRaises(SystemExit):
            self.run_it(self.file("other.tsv", [], "play\tms"))

    def test_a_cut_play_and_the_first_picture(self) -> None:
        code, said = self.run_it(self.file("cut.tsv", ["1\tcontrol.press\tg\tpress\t0\t1\t1\t\t1\t1\t0\truns", "1\tcontrol.press\tg\tpress\t1\t1\t1\t9\t1\t1\t0\tcut"]))
        self.assertEqual((code, said.splitlines()[1].split()[:4]), (0, ["control.press", "1", "1", "1"]), said)


if __name__ == "__main__":
    unittest.main()
