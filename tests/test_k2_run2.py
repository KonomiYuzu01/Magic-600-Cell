"""What the driver of run 2 may never do. The run plays for days on another person's computer, and each of its units has to pass, so whatever the
surroundings do is a pause, and what a pause or a death leaves behind has to be as provable as what a run without one leaves.

What must never happen:

 A1  Somebody changes the program's files in a break, and nobody can say afterwards what was changed: also where the driver died and sealed nothing.
 A2  A unit ends because the program closed by itself, or because Windows or a person at the machine closed it. The solver ends a unit, and only a
     press of the solver that the program itself names shows that it closed the program.
 A3  A unit ends because a file turned up in its world, or because a cache of the graphics driver changed. Nor does such a file get to the program.
 A4  A death leaves a row that nobody can read, a private record in pieces, or an input without its press, so that a unit which was played to its end
     proves nothing.
 A5  A rehearsal calls a step failed because the program answered late, and leaves its rows to the next step.
 A6  A rehearsal takes for the solver's what the window did by itself; a balance is written down twice; a file that nobody could read is called clean.
 A7  A turn that takes long by right is broken off, or one that never ends is waited for without end, or costs the solver its time.

Each of these is played with the real driver on a real folder, with fakes for the window, the client and the clock. A1 to A4 and A7 are named cases of
the fault drill (k2_drill.py: `a-changed-…`, `a-program-that-closes-…`, `a-file-that-turned-up…`, `a-cache-…`, `a-turn-…`) and tests of
test_k2_driver.py; here stand A5, A6, and what A4 asks of a single row at each byte. Standard library only.
"""
from __future__ import annotations

import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import k2_drill as drill  # noqa: E402  (it puts the driver's folder on the path)
import test_k2_rehearse as reh  # noqa: E402

import calls  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import rehearse  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
from driver import Stop  # noqa: E402


def tearDownModule() -> None:
    drill.away(drill.made())


class Small(unittest.TestCase):
    """A5 and A6."""

    def setUp(self) -> None:
        self.rehearsal = reh.RehearseTest("test_never_a_paid_request")
        self.rehearsal.setUp()
        self.addCleanup(self.rehearsal.tearDown)

    def played(self, name: str, window: type, **more) -> dict:
        made = lambda world, clock: window(world, clock, build=self.rehearsal.build_id, **more)  # noqa: E731
        return self.rehearsal._run_rehearse(["M1"], self.rehearsal.root / name, win_factory=made)["tasks"][0]

    def test_a_program_that_answers_late(self) -> None:
        """What a commit brings comes seconds after the picture. It belongs to the step that asked for it, whether it is waited for or comes in halves."""
        class Late(reh.ScriptHostWindow):
            def _dispatch(self, row: str, **how) -> None:
                if not how.get("commit"):
                    return super()._dispatch(row, **how)
                self.later.append((self.clock.monotonic() + 4.0, lambda: reh.ScriptHostWindow._dispatch(self, row, **how)))

        class Halves(reh.ScriptHostWindow):
            def _emit_host(self, kind: str, **fields: object) -> None:
                if kind != "end" or fields["fate"] != "committed":
                    return super()._emit_host(kind, **fields)
                self.later.append((self.clock.monotonic() + 4.0, lambda: reh.ScriptHostWindow._emit_host(self, kind, **fields)))
        for window in (Late, Halves):
            with self.subTest(window.__name__):
                task = self.played(window.__name__, window)
                self.assertEqual((task["status"], task["playable"], [step["id"] for step in task["steps"] if step["status"] == "failed"]), ("played", True, []), task["steps"])

    def test_a_program_that_never_answers(self) -> None:
        """The wait has an end, and then the step says that nothing came."""
        class Deaf(reh.ScriptHostWindow):
            def _dispatch(self, row: str, **how) -> None:
                pass
        task = self.played("deaf", Deaf)
        self.assertFalse(task["playable"])
        self.assertIn("no dispatch", " | ".join(step["why"] for step in task["steps"]))

    def test_what_the_window_stores_by_itself(self) -> None:
        """The window writes down its layout some frames after a press, under no press of its own. That is not another command of the step."""
        step = {"id": "9", "command": "session.undo", "expect": {"outcome": "refused"}}
        still, table = {"last": "a", "length": 1, "moves": 0, "session": "s"}, rehearse.load_table()

        def held(*rows: tuple) -> tuple:
            bodies = [{"from": "host", "launch": 1, "kind": "press", "id": 5}, *(
                {"from": "host", "launch": 1, "kind": "dispatch", "id": 7 + at, "row": reh.sha(row), "press": by} for at, (row, by) in enumerate(rows))]
            return rehearse.verify_step("B1", step, [{"body": body} for body in bodies], still, still, 1, 1, {}, {}, table, [])
        self.assertEqual(held(), ("not compared", table["uncompared"]["refused"]))
        self.assertEqual(held(("work.layout.set", 0), ("work.layout.set", 5)), ("not compared", table["uncompared"]["refused"]))
        self.assertEqual(held(("work.layout.set", 0), ("session.redo", 5))[0], "failed")
        step["command"] = "density.preset.set"  # that one is told as a layout, so here it is the step's own
        self.assertEqual(held(("work.layout.set", 5))[0], "failed")

    def test_a_balance_that_is_written_down_twice(self) -> None:
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(spend, "LEDGER", Path(folder) / "ledger.jsonl"):
            spend.Ledger().create()
            calls.begin("run2", 3, 5600)
            calls.after("run2", 5600)  # no call was needed, and that is a balance after the run
            for _ in range(2):
                self.assertRaisesRegex(Stop, "budget refused.*no call", calls.after, "run2", 5500)
            calls.take("run2/M1/1")
            calls.after("run2", "5500")
            self.assertRaisesRegex(Stop, "budget refused.*no call", calls.after, "run2", 5400)
            self.assertEqual((calls.taken("run2"), len(calls.balances("run2"))), ((1, 3), 2))
            self.assertIn("5500", calls.balances("run2")[1])

    def test_a_cache_that_nobody_can_read(self) -> None:
        """While the program runs its caches are its own. Once it has closed, one that cannot be read is said, as each other file is."""
        with tempfile.TemporaryDirectory() as folder:
            world, program = Path(folder) / "world", Path(folder) / "program"
            for name in ("home/local/DXCache/a.bin", "home/local/D3DSCache/b.lock", "files/plan.6cs"):
                (world / name).parent.mkdir(parents=True, exist_ok=True)
                (world / name).write_bytes(b"data")
            program.mkdir()
            looks = surroundings.Search(["Ada Lovelace"], program, {}).at(world, [], {}, {})
            real, held = Path.read_bytes, {"a.bin"}

            def read(path: Path) -> bytes:
                if path.name in held:
                    raise PermissionError(13, "another program holds it")
                return real(path)
            with mock.patch.object(Path, "read_bytes", read):
                self.assertEqual((looks(), looks.closed()), ([], ["home/local/DXCache/a.bin cannot be read"]))
            self.assertEqual(looks.closed(), [])
            (world / "home/local/DXCache/a.bin").write_bytes(b"by Ada Lovelace")
            self.assertEqual(looks.closed(), ["home/local/DXCache/a.bin holds private text 1"])


class Rows(unittest.TestCase):
    """A4: a row that was being written as the power failed. No row that anybody can still know of is lost, and none is there that was not true."""

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        (self.folder / "world").mkdir()
        still = mock.patch.object(record.time, "time", return_value=1798691400.125)  # each row of a kind is as long as the other
        still.start()
        self.addCleanup(still.stop)

    def evidence(self) -> record.Evidence:
        return record.Evidence(self.folder / "evidence", self.folder / "world", self.folder / "marks" / "one.json")

    def logs(self) -> list[bytes]:
        return [path.read_bytes() for path in sorted((self.folder / "evidence").glob("log-*.jsonl"))]

    def broken(self, kind: str, left: int | None, zeros: int = 0, first: bool = False) -> bytes:
        """A driver writes a row of this kind, and the power fails after so many bytes of it, or before the log got any if `left` is None. The disk
        may have kept room for more. Answers the row."""
        shutil.rmtree(self.folder / "evidence", ignore_errors=True)
        shutil.rmtree(self.folder / "marks", ignore_errors=True)
        kept = self.evidence()
        if not first:
            kept.put("began")
        whole = []

        def append(tail, line: bytes) -> None:
            whole.append(line)
            if left is not None:
                with open(tail.path, "ab") as file:
                    file.write(line[:left] + bytes(zeros))
            raise SystemExit
        with mock.patch.object(spend.Tail, "append", append), self.assertRaises(SystemExit):
            kept.put(kind, outcome="done", events=[["key", "U", True, 1.5]])
        return whole[0]

    def test_a_row_that_was_cut_off_at_any_byte(self) -> None:
        """One that tells of something that had happened is there afterwards, letter by letter. One that only said what comes next is gone."""
        for kind, stays in (("became", True), ("reply", True), ("input", False), ("result", False)):
            size = len(self.broken(kind, None))
            for zeros in (1, 90):  # the row is whole, whatever kind it is, and only the zeros go
                line = self.broken(kind, size, zeros)
                self.assertEqual(([row["kind"] for row in self.evidence().rows], b"".join(self.logs()).endswith(line)), (["began", kind], True))
            for left, zeros in ((None, 0), *((left, 0) for left in range(size)), (0, 7), (5, 40), (size - 1, 1)):
                with self.subTest(kind, left=left, zeros=zeros):
                    line = self.broken(kind, left, zeros)
                    now = self.evidence()
                    self.assertEqual([row["kind"] for row in now.rows], ["began"] + [kind] * stays)
                    self.assertEqual((b"".join(self.logs()).endswith(line), now.torn), (stays, []))
                    now.put("began")
                    self.assertFalse(any("torn" in row for row in self.evidence().rows))

    def test_the_first_row_of_all(self) -> None:
        """An empty log would say that a row was lost."""
        for left in (0, 1, 30):
            self.broken("began", left, first=True)
            self.assertEqual((self.evidence().rows, self.logs()), ([], []))
            self.evidence().put("began")
            self.assertEqual(len(self.logs()), 1)

    def test_a_death_while_it_is_healed(self) -> None:
        """It is healed once more, and the row is there once."""
        for kind, stays in (("became", True), ("input", False)):
            self.broken(kind, 20)
            with mock.patch.object(record.os, "fsync", side_effect=SystemExit), self.assertRaises(SystemExit):
                self.evidence()
            self.assertEqual([row["kind"] for row in self.evidence().rows], ["began"] + [kind] * stays)

    def test_what_nobody_was_writing_is_not_healed(self) -> None:
        """Something else behind the last row, or a whole row that was changed, is what it always was: named, or damage."""
        self.broken("became", 20)
        path = self.folder / "evidence" / "log-1.jsonl"
        data = path.read_bytes()
        path.write_bytes(data[:-3] + b"xyz")
        self.assertEqual((len(self.evidence().torn), path.read_bytes()), (1, data[:-3] + b"xyz"))
        self.broken("became", 20)
        path.write_bytes(path.read_bytes().replace(b'"kind": "began"', b'"kind": "begun"'))
        self.assertRaises(record.Damaged, self.evidence)

    def test_a_log_that_gets_long(self) -> None:
        """The checker reads 64 MiB of a log, and run 1 wrote 3 MB an hour. The rows go on in the next one, in one chain, also after a cut."""
        self.assertLess(record.LOG, 64 << 20)
        with mock.patch.object(record, "LOG", 900):
            kept = self.evidence()
            for number in range(40):
                kept.put("client", report={"number": number})
            self.assertGreater(len(self.logs()), 5)
            self.assertTrue(all(0 < len(log) <= 900 for log in self.logs()))
            again = self.evidence()
            self.assertEqual([row["report"]["number"] for row in again.rows], [*range(40)])
            kept = self.evidence()
            while len(self.logs()) < 9 or self.logs()[-1].count(b"\n") < 2:
                kept.put("client", report={"number": 0})

    def test_a_private_record_has_room_for_days(self) -> None:
        """Run 1 wrote 17 to 23 MB an hour, and the whole standard puzzle takes 25 to 35 hours."""
        self.assertGreater(private_record.WHOLE, 2 * 35 * 23_000_000)


if __name__ == "__main__":
    unittest.main()
