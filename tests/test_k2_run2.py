"""What the driver of run 2 may never do. The run plays for days on another person's computer, and each of its units has to pass, so whatever the
surroundings do is a pause, and what a pause or a death leaves behind has to be as provable as what a run without one leaves.

What must never happen:

 A1  Somebody changes the program's files in a break, and nobody can say afterwards what was changed: also where the driver died and sealed nothing.
 A2  A unit ends because the program closed, whether by itself, by Windows, by a person at the machine or by a wrong key of the solver, who ends a unit
     with words alone.
 A3  A unit ends because a file turned up in its world, or because a cache of the graphics driver changed. Nor does such a file get to the program.
 A4  A death leaves a row that nobody can read, a private record in pieces, or an input without its press, so that a unit which was played to its end
     proves nothing.
 A5  A rehearsal calls a step failed because the program answered late, and leaves its rows to the next step.
 A6  A rehearsal takes for the solver's what the window did by itself; a balance is written down twice; a file that nobody could read is called clean.
 A7  A turn that takes long by right is broken off, or one that never ends is waited for without end, or costs the solver its time.

 B1  A decision is lost, counted twice or done twice because the quota ended, or because the unit went over to the API or back, at whatever point.
 B2  A request costs money that no cap in code allows, or although the subscription would go on soon, or in a unit that has to stay on it. None is paid twice.
 B3  The run stands still though it could go on: it sleeps past a reset, waits for days without a word, or starts again and again against a used-up quota.
 B4  Nobody can say afterwards which way a decision came.
 B5  A short unit begins that the rest of the quota cannot carry: it has one conversation, and a break is its end.
 B6  The key stands in a file, a row, a message or the environment of the subscription's client.
 B7  The run needs a person, or has changed its way, and says nothing; or it says more than a line.
 B8  A closed lid, a restart or a killed driver in the middle of a wait changes what comes next.

 C1  A unit begins on the other machine though a file did not arrive, arrived otherwise, or stands in a place of this one.
 C2  The folder names this machine, its person or a place of it, or holds a hidden start state or a reference solution.
 C3  A start that was killed while it laid the run out leaves half a run that plays, or one that no start can go on with; or a later start makes units anew
     that have played.
 C4  The machine lacks something, and the run begins and breaks off in the middle, or nobody says what to do.
 C5  A run begins whose limits the owner has not decided.
 C6  A unit is used up, or a long one ends for good, because the program does not run there, draws with another card than the screen hangs on, or finds
     another scale or screen than at the first start.
 C7  A unit begins with a program and a judge that do not belong together, so that days later nobody can prove it; or a judge that cannot work on a machine
     calls a unit unprovable there.

Each of these is played with the real driver on a real folder, with fakes for the window, the client and the clock. A1 to A4 and A7 are named cases of
the fault drill (k2_drill.py: `a-changed-…`, `a-program-that-closes-…`, `a-file-that-turned-up…`, `a-cache-…`, `a-turn-…`) and tests of
test_k2_driver.py; here stand A5, A6, and what A4 asks of a single row at each byte. For B1, B4 and B6 the drill ends the quota at each word of the
client, goes over to the API and makes each fault at each place there; here stands what comes next after each answer of the driver. For C1 and C2 the
folder is packed, moved to another place and played there by its own Python, with the fakes of the drill. C6 stands here for the first start, and in
test_k2_driver.py (LongUnits) for each later one. C7 stands here with bytes in the judge's place: no test starts a judge. Standard library only.
"""
from __future__ import annotations

import itertools
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import k2_drill as drill  # noqa: E402  (it puts the driver's folder on the path)
import test_k2_rehearse as reh  # noqa: E402

import calls  # noqa: E402
import cards  # noqa: E402
import check  # noqa: E402
import conduct  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fakes  # noqa: E402
import fixtures  # noqa: E402
import judge_runs  # noqa: E402
import pack  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import ready  # noqa: E402
import record  # noqa: E402
import rehearse  # noqa: E402
import spend  # noqa: E402
import start  # noqa: E402
import surroundings  # noqa: E402
import unit  # noqa: E402
from driver import Stop  # noqa: E402


FITS = judge_runs.fits  # as it is, where the tests of the folder put another one in its place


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


class World:
    """What a run meets, without the driver: a subscription whose window fills and begins anew, a paid way with a cap, a network, and a person's clock.
    Each start plays some decisions the way it is told to, as play.py answers it."""

    def __init__(self, dice: random.Random, folder: Path, cap: float = 80.0, keyed: bool = True) -> None:
        self.dice, self.now, self.cap, self.keyed, self.spent = dice, 1_798_700_000.0, cap, keyed, 0.0
        self.used, self.resets, self.log = 0.0, self.now + 5 * 3600, []
        self.done, self.need = {"M1-1": 0, "ES-1": 0, "M2-1": 0}, {"M1-1": 20, "ES-1": 900, "M2-1": 25}
        self.idle, self.over = {}, set()
        (folder / "run.json").write_text(json.dumps({"run": "run2", "units": [*self.done], "carry": True}), encoding="utf-8")
        for name in self.done:
            (folder / name).mkdir()
            (folder / name / "unit.json").write_text(json.dumps({"unit": f"run2/{name[:2]}/1", "long": name == "ES-1"}), encoding="utf-8")

    def time(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.now += seconds
        if self.dice.random() < 0.0002:  # somebody closed the lid
            self.now += self.dice.uniform(60, 9 * 3600)
        self.anew()

    def anew(self) -> None:
        while self.now >= self.resets:
            self.used, self.resets = 0.0, self.resets + 5 * 3600

    def closed(self, unit: str, carry: bool) -> str | None:
        return "the cap is reached" if self.spent > self.cap - 6 else None if self.keyed else "there is no key"

    def start(self, path: Path, way: str, back_at: float | None) -> dict | None:
        name, long = path.parent.name, path.parent.name == "ES-1"
        assert way != conduct.PAID or self.now < back_at, "paid, and the subscription had gone on before"
        self.log.append((self.now, name, way, self.used, self.resets))
        self.now += 30
        quota = {"window": "five_hour", "used": 1.0, "resets": round(self.resets)}
        idle = lambda: self.idle.__setitem__(name, self.idle.get(name, 0) + 1) or {"starts": self.idle[name]}  # noqa: E731
        if way != conduct.PAID and self.used >= (0.95 if long else 0.85):
            return {"class": "paused" if long else "not begun", "reason": "no reply", "note": "", "stops_run": False, "quota": quota, **idle()}
        if (chance := self.dice.random()) < 0.05:  # the network is gone
            return {"class": "paused" if long else "not begun", "reason": "no reply", "note": "", "stops_run": False, "again": True, **idle()}
        if chance < 0.08 and long:
            return None  # the driver was killed
        self.idle[name] = 0
        for _ in range(self.need[name] if not long else 80 if way == conduct.PAID else 250):
            self.done[name], self.now = self.done[name] + 1, self.now + 15
            self.anew()
            if way == conduct.PAID:
                self.spent += 0.05
            else:
                self.used += self.dice.choice((0.0004, 0.004))
            if self.done[name] >= self.need[name]:
                self.over.add(name)
                return {"class": "finished", "reason": "finish", "stops_run": False, "used": {}}
            if long and (way != conduct.PAID and self.used >= 0.95 or way == conduct.PAID and self.now >= back_at):
                break
        assert long, "a short unit broke off"
        return {"class": "paused", "reason": "paused", "note": "", "stops_run": False, "used": {}, **({"quota": quota} if way != conduct.PAID and self.used >= 0.95 else {})}


class Next(unittest.TestCase):
    """B2, B3, B5, B7 and B8: what comes after each start."""

    def test_after_every_answer(self) -> None:
        now = 1_798_700_000.0
        quotas = [None, *({"window": "five_hour", "used": used, "resets": resets} for used in (0.95, 1.0) for resets in (
            None, int(now) - 7200, int(now) - 1, int(now) + 60, int(now) + 3500, int(now) + 4000, int(now) + 6 * 86400, int(now) + 30 * 86400))]
        kinds = [("paused", reason) for reason in driver.REASONS] + [("not begun", "x"), ("finished", "finish"), ("solver", "decisions used up")]
        count = 0
        for (kind, reason), quota, again, stops, (way, back_at), idle, single, shut in itertools.product(
                kinds, quotas, (False, True), (False, True), ((conduct.OWN, None), (conduct.PAID, now + 9000), (conduct.PAID, now - 1)), (0, 1, 3, 5, 40), (False, True), (None, "no key")):
            if single and way == conduct.PAID or quota and way == conduct.PAID:
                continue
            answer = {"class": kind, "reason": reason, "note": "", "stops_run": stops, "again": again, **({"quota": quota} if quota else {})}
            step, count = conduct.after(answer, way, back_at, now, idle, single, shut), count + 1
            said = (answer, way, idle, single, shut, step)
            self.assertEqual(step.do == "over", kind in ("finished", "solver"), said)
            self.assertEqual(step.do == "person", kind == "not begun" and not again and not quota, said)
            self.assertNotIn("\n", step.why)
            self.assertLess(len(step.why), 230)
            if step.do in ("over", "person"):
                self.assertTrue(step.why, said)
                continue
            if step.way == conduct.PAID:  # B2: never while the subscription goes on soon, and always with a moment to go back
                self.assertTrue(not single and not shut and step.back_at > now, said)
                self.assertTrue(way == conduct.PAID or quota and quota["resets"] and quota["resets"] - now > conduct.SOON - conduct.LATER, said)
            elif quota:  # B3: neither at once against a used-up quota, nor long after it began anew
                self.assertGreater(step.at, now, said)
                self.assertLessEqual(step.at, max(now + conduct.BLIND, min((quota["resets"] or 0), now + 7 * 86400) + conduct.LATER), said)
            if step.way != way or step.do == "wait" or idle >= driver.STARTS or stops:
                self.assertTrue(step.why, said)  # B7
        self.assertGreater(count, 40_000)
        died = conduct.after(None, conduct.OWN, None, now, 1, False, None)
        self.assertEqual((died.do, died.way, died.at), ("play", conduct.OWN, now + 5))

    def test_a_run_of_days(self) -> None:
        """Whatever the quota, the network, the lid and the driver do, every unit gets its end, money is spent only while the quota is used up, no short unit
        begins on what is left of it, and nobody waits while the subscription would go on."""
        for seed in range(60):
            with self.subTest(seed=seed), tempfile.TemporaryDirectory() as folder:
                dice = random.Random(seed)
                world = World(dice, Path(folder), cap=dice.choice((8.0, 20.0, 80.0)), keyed=dice.random() < 0.8)
                said: list[str] = []
                run = conduct.Conductor(Path(folder), world.start, world, said.append)
                with mock.patch.object(conduct, "closed", world.closed), mock.patch.object(conduct, "result", lambda path: None), mock.patch.object(
                        conduct.spend, "Ledger", lambda: SimpleNamespace(room=lambda unit: (0, 0, None))):
                    self.assertEqual(run.play(), "over")
                self.assertEqual(world.over, {*world.done})
                self.assertLessEqual(world.spent, world.cap)
                for (now, name, way, used, resets), after in zip(world.log, [*world.log[1:], None]):
                    if way == conduct.PAID:
                        self.assertTrue(world.keyed and name == "ES-1")
                    elif after and used >= 0.95:  # the next start comes as soon as the window begins anew, or at once over the API
                        self.assertTrue(after[2] == conduct.PAID or after[0] - now <= resets - now + 9 * 3600 + 400)
                self.assertEqual(len(said), len([one for one, other in zip(said, [None, *said]) if one[7:] != (other or "")[7:]]))

    def test_a_wait_is_by_the_clock_on_the_wall(self) -> None:
        """The machine sleeps for nine hours in the middle of a wait of two, and is asked for a rest in another one."""
        with tempfile.TemporaryDirectory() as folder:
            world = World(random.Random(1), Path(folder))
            run, slept = conduct.Conductor(Path(folder), world.start, world, lambda line: None), []

            def sleep(seconds: float) -> None:
                slept.append(seconds)
                world.now += 9 * 3600 if len(slept) == 5 else seconds
            world.sleep = sleep
            self.assertTrue(run.waits(world.now + 7200))
            self.assertEqual(len(slept), 5)
            (Path(folder) / play.REST).touch()
            self.assertFalse(run.waits(world.now + 7200))
            self.assertEqual(len(slept), 5)

    def test_who_was_killed_goes_on_from_the_evidence(self) -> None:
        """Nothing of a former process is needed: a unit with an end is over, one without is played, and the state is read from the rows."""
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            world = World(random.Random(1), root)
            self.assertEqual(conduct.state(root), "0 of 3 units are over; not started yet")
            for name, rows in (("M1-1", [{"kind": "result", "class": "solver", "reason": "decisions used up", "stops_run": False}]), ("ES-1", [
                    {"kind": "told", "text": "1 done.\nLeft: 12 decisions, 7 actions, 3 minutes.\nDecisions left"}, {"kind": "result", "class": "paused"}])):
                (root / name / "evidence").mkdir()
                (root / name / "evidence" / "log-1.jsonl").write_bytes(b"".join(json.dumps(row).encode() + b"\n" for row in rows) + b'{"kind": "res')
            run, played = conduct.Conductor(root, lambda path, *given: played.append(path.parent.name) or {"class": "not begun", "reason": "gone", "stops_run": True}, world,
                                            lambda line: None), []
            with mock.patch.object(conduct, "closed", world.closed):
                self.assertEqual((run.play(), played), ("person", ["ES-1"]))
            self.assertRegex(conduct.state(root), r"^1 of 3 units are over; \d\d:\d\d ES-1 \(2 of 3\): cannot begin: gone \| Left: 12 decisions, 7 actions, 3 minutes\.$")

    def test_a_wait_before_a_paid_start_may_go_past_the_moment_to_go_back(self) -> None:
        """The network is gone just before the quota begins anew, or the lid closes in the seconds before the next paid start."""
        for left, lid in ((20, 0), (4000, 9 * 3600)):
            with self.subTest(left=left), tempfile.TemporaryDirectory() as folder:
                world, came, said = World(random.Random(1), Path(folder)), [], []
                back_at = world.now + left
                failed = {"class": "paused", "reason": "no reply", "note": "", "stops_run": False}
                answers = iter([failed | {"quota": {"window": "five_hour", "used": 1.0, "resets": 1}}, failed | {"starts": 2}, failed | {"class": "solver"}])
                world.sleep = lambda seconds: setattr(world, "now", world.now + seconds + lid)

                def plays(path: Path, way: str, back: float | None) -> dict:
                    came.append((way, world.now < back_at))
                    return next(answers)
                run = conduct.Conductor(Path(folder), plays, world, said.append)
                real = conduct.after

                def after(answer: dict, *given) -> conduct.Next:
                    return real(answer, *given) if "quota" not in answer else conduct.Next("play", conduct.PAID, world.now, back_at)
                with mock.patch.object(conduct, "closed", lambda *given: None), mock.patch.object(conduct, "after", after), mock.patch.object(conduct, "spent", str):
                    self.assertEqual(run.unit("ES-1"), "over")
                self.assertEqual(came, [(conduct.OWN, True), (conduct.PAID, True), (conduct.OWN, False)])
                self.assertIn("goes on with the subscription", said[-3])

    def test_only_what_still_holds_after_an_end_stops_the_run(self) -> None:
        """A driver that died right after the solver's own end of a long unit took nothing from it, and the next unit begins. Any other stop waits for a person."""
        for beside, how, told in (([["driver died", "after row 9"]], "over", 0), ([], "person", 1), ([["driver died", "x"], ["keys still down", "y"]], "person", 1)):
            with self.subTest(beside=beside), tempfile.TemporaryDirectory() as folder:
                root, said = Path(folder), []
                world = World(random.Random(1), root)

                def plays(path: Path, *given) -> dict:
                    end = {"kind": "result", "class": "finished", "reason": "finish", "stops_run": path.parent.name == "ES-1", "used": {}, "beside": beside}
                    (path.parent / "evidence").mkdir()
                    (path.parent / "evidence" / "log-1.jsonl").write_text(json.dumps(end) + "\n", encoding="utf-8")
                    return end
                with mock.patch.object(conduct, "closed", world.closed):
                    self.assertEqual(conduct.Conductor(root, plays, world, said.append).play(), how)
                self.assertEqual((sum("NEEDS YOU" in line for line in said), (root / "M2-1" / "evidence").exists()), (told, how == "over"))

    def test_the_paid_way_is_open_only_with_all_that_it_needs(self) -> None:
        """B2, B6: the owner's word in run.json, a key, a ledger that nothing has stopped, and room under the cap. No reason holds anything of the key."""
        key = "sk-ant-" + "q" * 40
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(spend, "LEDGER", Path(folder) / "ledger.jsonl"), mock.patch.dict(conduct.play.os.environ, {play.KEY: key}):
            self.assertRegex(conduct.closed("run2/ES/1", True), "the ledger cannot be read")
            spend.Ledger().create()
            self.assertIsNone(conduct.closed("run2/ES/1", True))
            self.assertRegex(conduct.closed("run2/ES/1", False), "no paid way")
            for bad in ("", key + " x"):
                with mock.patch.dict(conduct.play.os.environ, {play.KEY: bad}):
                    self.assertEqual(conduct.closed("run2/ES/1", True), f"there is no {play.KEY} in the environment")
            with mock.patch.object(spend, "CAP", 5 * spend.USD):
                self.assertRegex(conduct.closed("run2/ES/1", True), "USD 5.00 is left")
            with mock.patch.object(spend.Ledger, "room", lambda *_: (9 * spend.USD, 0, "no cache")):
                self.assertRegex(conduct.closed("run2/ES/1", True), "stopped it: no cache")


class Ready(unittest.TestCase):
    """The check of a machine: what is wrong is named with what to do, what cannot be read is never fine, and no line says whose machine it is."""
    GOOD = {"windows": 26100, "python": (3, 14), "screen": {"card": "NVIDIA GeForce RTX 4070 Laptop GPU", "width": 2560, "height": 1600, "hertz": 165, "dpi": 96},
            "keyboard": 0x0409, "swapped": False, "sticky": "506", "sleep": [0, 600], "lid": [0, 1], "mains": True, "updates": 1_798_700_000 + 7 * 86400,
            "now": 1_798_700_000.0, "packed": 1_798_600_000.0, "free": 210.0, "folder": "C:\\m600\\run2", "home": "C:\\Users\\Somebody", "logins": ["C:\\m600\\login"],
            "signed": [True], "client": True, "programs": True, "refused": [], "carry": True, "keyed": True, "ledger": "whole", "sealed": None, "begun": False}
    SEALED = {"card": GOOD["screen"]["card"], "screen": {name: value for name, value in GOOD["screen"].items() if name != "card"}}

    def said(self, **changed) -> list[tuple[str, str]]:
        return ready.judged(self.GOOD | changed)

    def test_a_good_machine_and_each_fault_by_itself(self) -> None:
        good = self.said()
        self.assertEqual([word for word, _ in good], ["ok"] * (len(good) - 1) + ["LOOK"])
        screen = self.GOOD["screen"]
        for changed, word, words in (
                ({"windows": 19045}, "CHANGE", "Windows 11"), ({"python": (3, 12)}, "CHANGE", "3.14"), ({"programs": False}, "CHANGE", "program's folder"),
                ({"client": False}, "CHANGE", "Claude Code"), ({"screen": screen | {"card": "Intel(R) Iris(R) Xe Graphics"}}, "LOOK", "as in many laptops"),
                ({"sealed": self.SEALED | {"card": "Card 2"}}, "LOOK", "sealed on Card 2"), ({"sealed": self.SEALED, "screen": screen | {"width": 1920, "height": 1200}}, "CHANGE", "2560 by 1600 at 100%"),
                ({"free": 9.0, "begun": True}, "CHANGE", "10"),
                ({"screen": screen | {"height": 768}}, "CHANGE", "too small"), ({"screen": screen | {"dpi": 144}}, "LOOK", "150%"), ({"keyboard": 0x0809}, "CHANGE", "US one"),
                ({"keyboard": None}, "LOOK", "could not be read"), ({"swapped": True, "keyboard": 0}, "CHANGE", "mouse buttons"), ({"sticky": "510"}, "CHANGE", "sticky keys"),
                ({"sticky": None}, "LOOK", "sticky keys"), ({"mains": False}, "CHANGE", "battery"), ({"mains": None}, "LOOK", "plugged in"), ({"sleep": [1800, 600]}, "LOOK", "Never"),
                ({"sleep": None}, "LOOK", "Never"), ({"lid": [1, 1]}, "LOOK", "lid"), ({"lid": None}, "LOOK", "lid"), ({"updates": None}, "LOOK", "Pause updates"),
                ({"updates": 1_798_700_000 + 3600}, "LOOK", "Pause updates"), ({"now": 1_798_500_000.0}, "CHANGE", "clock"), ({"packed": None}, "LOOK", "Is that right?"),
                ({"folder": "C:\\my runs\\run2"}, "CHANGE", "short"), ({"folder": "C:\\l\u00e4ufe"}, "CHANGE", "short"), ({"folder": "C:\\" + "a" * 70}, "CHANGE", "60"),
                ({"folder": "C:\\Users\\Somebody\\run2"}, "CHANGE", "names you"), ({"logins": ["c:\\users\\somebody\\login"]}, "CHANGE", "names you"), ({"free": 12.0}, "CHANGE", "40"),
                ({"signed": [False]}, "CHANGE", "sign in yourself"), ({"signed": [None]}, "CHANGE", "sign in there yourself"), ({"ledger": None}, "CHANGE", "spend.py create"),
                ({"ledger": "a request without an end"}, "CHANGE", "person"), ({"keyed": False}, "LOOK", "no key"), ({"refused": ["ES cannot start"] * 2}, "CHANGE", "ES cannot start")):
            with self.subTest(changed=changed):
                more = [one for one in self.said(**changed) if one not in good and one[0] != "ok"]
                self.assertEqual([one[0] for one in more], [word], more)
                self.assertIn(words, more[0][1])

    def test_a_run_that_has_begun(self) -> None:
        """The card is the seal's, whatever the screen hangs on, a laptop may draw its screen less often, and the disk needs room for the rest alone."""
        screen = self.GOOD["screen"] | {"card": "Intel(R) Iris(R) Xe Graphics", "hertz": 60}
        self.assertEqual(self.said(sealed=self.SEALED, begun=True, screen=screen, free=12.0)[:-1], [(word, line.replace("210 GB", "12 GB")) for word, line in self.said()][:-1])

    def test_what_nobody_could_read_is_never_fine(self) -> None:
        """All that `machine` may answer with None at once: each is a line of its own that asks a person."""
        unknown = dict.fromkeys(("screen", "keyboard", "sticky", "mains", "sleep", "lid", "updates", "packed"))
        self.assertEqual(sum(word == "ok" for word, _ in self.said()) - sum(word == "ok" for word, _ in self.said(**unknown)), 10)  # the screen has three lines

    def test_no_line_names_the_person_or_a_place(self) -> None:
        for changed in ({}, {"folder": "C:\\Users\\Somebody\\run2", "logins": ["C:\\Users\\Somebody\\login"], "signed": [None], "client": False}):
            text = "\n".join(line for _, line in self.said(**changed))
            self.assertNotRegex(text, r"(?i)somebody|run2\\|login\\")


class Opens(fakes.Windows):
    """The program on the other machine: it opens, draws, and names a card that the screen does not hang on. What is given goes wrong."""

    def __init__(self, dies: int | None = None, closes: int = 0, log: str = fakes.LOG.format("Card 7"), said: dict | None = None, other: dict | None = None,
                 small: tuple | None = None, **more) -> None:
        super().__init__({"size 1": small} if small else {})
        self.dies, self.closes, self.named, self.says, self.other = dies, closes, log, said or {}, other or {}
        self.pixels = [b"\1\2\3\4" * (driver.SIZE[0] * driver.SIZE[1] - 1) + b"\0\0\0\0"]
        vars(self).update(more)

    def start(self, command, environment, folder, *given):
        events = Path(environment["M600_EVENTS_DIR"])
        said = fakes.READY | {"build": environment["M600_BUILD_IDENTITY"], "services": list(unit.SERVICES)} | self.says
        for name, text in (("ready.json", json.dumps(said)), ("godot.log", self.named), ("previews", "")):
            (events / name).write_text(text, encoding="utf-8")
        self.exit = self.dies
        return super().start(command, environment, folder)

    def ask_to_close(self, handle):
        self.exit = self.closes

    def screen(self, handle=None):
        return super().screen(handle) | (self.other if handle else {})


# What the packed folder's own Python does in the test: it lays the run out, and then plays the drill's unit, over the API and back, with what was packed.
THERE = """
import json, sys
from pathlib import Path
place = Path(sys.argv[1])
sys.path[:0] = [str(place / "driver" / "tests"), str(place / "driver" / "renderer" / "shell" / "k2_reference")]
import start, fakes
assert start.PLACE == place, start.PLACE
run = start.lay(start.PLACE, start.check.load(start.PACKED))
start.play.seal("trial", start.PLACE / "program", fakes.Windows())
units = [start.check.load(run / name / "unit.json") for name in start.check.load(run / "laid.json")["units"]]
import cards
kept = {"said": [line for _, line in start.ready.judged(start.ready.machine(run))], "units": units, "ledger": str(start.spend.LEDGER), "modules": sorted(
    str(Path(one.__file__)) for one in list(sys.modules.values()) if getattr(one, "__file__", None)), "cards": {one: cards.cards(one) for one in start.check.LEVELS}}
import k2_drill
base = k2_drill.Drill(True).base
print(json.dumps(kept | {"found": base.found, "end": base.end(), "requests": base.state.requests}))
"""


@unittest.skipUnless(sys.platform == "win32", "the folder is for Windows, and so is the Python in it")
class Journey(unittest.TestCase):
    """The folder for the other machine: what is in it, what it does there, and a first start that is killed at any point."""
    UNITS = [{"task": "M1", "number": 1, "safe": False}, {"task": "M4", "number": 1, "safe": True}]

    @classmethod
    def setUpClass(cls) -> None:
        cls.root = Path(tempfile.mkdtemp(prefix="k2-pack-"))
        cls.program, cls.starts = reh.make_product(cls.root / "program"), cls.root / "starts"
        for task in ("M1", "M2", "M4"):
            reh.make_start(cls.starts, task)
        for state in ("EJ4", "EJ4-h1", "ES"):  # EJ4-h1 stands for a hidden one
            shutil.copytree(cls.starts / "M1", cls.starts / state)
            (cls.starts / f"{state}.json").write_text(json.dumps({"task": state, "files_digest": fixtures.digest(cls.starts / state)}), encoding="utf-8")
        (cls.root / "claude.exe").write_bytes(b"claude.exe")
        (cls.root / "judge.exe").write_bytes(fakes.host())  # the judge holds the sources of its kernel as the program does
        fits = mock.patch.object(judge_runs, "fits", lambda *given: None)  # it starts the judge, and has a test of its own
        fits.start()
        cls.addClassCleanup(fits.stop)
        cls.packed = cls.made("packed", units=cls.UNITS)

    @classmethod
    def tearDownClass(cls) -> None:
        shutil.rmtree(cls.root, ignore_errors=True)

    @classmethod
    def made(cls, name: str, run: str = "trial", **more) -> Path:
        pack.make(cls.root / name, run, cls.program, cls.starts, cls.root / "claude.exe", cls.root / "judge.exe", **more)
        return cls.root / name

    @staticmethod
    def light() -> object:
        """Without a copy of Python, where nobody starts it."""
        def python(base: Path, out: Path) -> None:
            out.mkdir()
            (out / "python.exe").write_bytes(b"python")
        return mock.patch.object(pack, "python", python)

    def test_what_is_in_it(self) -> None:
        names = sorted(path.relative_to(self.packed).as_posix() for path in self.packed.rglob("*") if path.is_file())
        rust = [path for part in ("program", "judge") for path in (self.packed / part).rglob("*.*") if path.suffix == ".exe" or path.name == Path(facts.build_product.HOST_DLL).name]
        self.assertGreaterEqual(len(rust), 3)
        self.assertFalse([path.name for path in rust if not (path.parent / "vcruntime140.dll").is_file()])  # a new Windows does not have it
        self.assertEqual({name.partition("/")[0] for name in names}, {"go.cmd", "HOW.txt", *start.PARTS})
        self.assertEqual([path.name for path in sorted((self.packed / "starts").iterdir())], ["M1", "M1.json", "M4", "M4.json"])
        self.assertFalse([name for name in names if "scripts" in name or "rehearse" in name or "ej_words" in name or "start.rs" in name or name.endswith(".pyc")])
        self.assertTrue((self.packed / "go.cmd").read_bytes().startswith(b"@echo off\r\n"))
        here = [str(self.root), str(Path.home()), str(check.ROOT), str(Path(sys.base_prefix))]
        forms = [form.lower().encode(code) for text in here for form in (text, text.replace("\\", "/"), text.replace("\\", "\\\\")) for code in ("utf-8", "utf-16-le")]
        for name in names:
            data = (self.packed / name).read_bytes().lower()
            self.assertFalse([form for form in forms if form in data], name)

    def test_it_plays_in_another_place_with_its_own_python(self) -> None:
        home, place = self.root / "home", self.root / "elsewhere" / "run2"
        home.mkdir()
        shutil.copytree(self.packed, place)
        (place / "driver" / "tests").mkdir()
        for name in ("k2_drill.py", "fakes.py"):
            shutil.copyfile(Path(__file__).with_name(name), place / "driver" / "tests" / name)
        temp = self.root / "temp"
        temp.mkdir()
        system = os.environ["SYSTEMROOT"]
        done = subprocess.run([str(place / "python" / "python.exe"), "-E", "-s", "-B", "-c", THERE, str(place)], capture_output=True, text=True, encoding="utf-8", cwd=home, env={
            "SYSTEMROOT": system, "PATH": f"{system}\\System32", "USERPROFILE": str(home), "USERNAME": "somebody-else", "TEMP": str(temp), "TMP": str(temp), "PYTHONUTF8": "1"})
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        told = json.loads(done.stdout)
        self.assertEqual((told["found"], told["end"], told["requests"] > 0), ([], "finish", True))
        self.assertEqual(told["cards"], {level: cards.cards(level) for level in check.LEVELS})
        self.assertGreater(len(told["cards"]["researcher"]), 1000)
        self.assertEqual([one["unit"] for one in told["units"]], ["trial/M1/1", "trial/M4/1"])
        self.assertEqual([one["safe"] for one in told["units"]], [False, True])
        for one in told["units"]:
            for path in (one["start"], one["world"], one["program"], one["private"], one["login"], one["record"]["folder"], *one["client"]):
                self.assertTrue(Path(path).is_relative_to(place), path)
        self.assertTrue(Path(told["ledger"]).is_relative_to(home))
        self.assertFalse([path for path in told["modules"] if not Path(path).is_relative_to(place)])
        self.assertFalse([line for line in told["said"] if "would not begin" in line])

    def test_what_did_not_arrive_is_named(self) -> None:
        with self.light():
            place = self.made("arrives", units=self.UNITS)
        packed = check.load(place / "driver" / "packed.json")
        start.arrived(place, packed)
        (place / "program" / play.NAMED).write_text("{}", encoding="utf-8")  # the seal's own
        start.arrived(place, packed)
        for part in ("driver/renderer/shell/k2_reference/play.py", "program/game.exe", "starts/M1.json", "client/claude.exe", "judge/c600-k2-judge.exe"):
            with self.subTest(part):
                path, data = place / part, (place / part).read_bytes()
                for now in (data[:-1], data[:-1] + b"?", None):
                    path.write_bytes(now) if now is not None else path.unlink()
                    self.assertRaisesRegex(Stop, f"the first is {part}", start.arrived, place, packed)
                path.write_bytes(data)
        (place / "program" / "more.dll").write_bytes(b"more")
        self.assertRaisesRegex(Stop, "the first is program/more.dll", start.arrived, place, packed)

    def test_a_first_start_that_is_killed_begins_anew(self) -> None:
        """At each thing that it makes: the ledger, each unit, the list of them, the look at the program, the seal, and the run's own file, which comes last."""
        with self.light():
            whole = self.made("whole", units=self.UNITS)
        packed = check.load(whole / "driver" / "packed.json")
        for number, (owner, name, file) in enumerate(((spend.Ledger, "create", ""), (unit, "make", ""), (spend, "replaced", "laid.json"), (start, "tried", ""), (play, "seal", ""),
                                                      (spend, "replaced", "run.json"))):
            for after in (False, True):
                with self.subTest(name, file=file, after=after):
                    place = self.root / f"killed-{number}-{after}"
                    shutil.copytree(whole, place)
                    real = getattr(owner, name)

                    def dies(*given, **more):
                        if file and Path(given[0]) != place / "run" / file:  # the seal has one of the same name
                            return real(*given, **more)
                        if after:
                            real(*given, **more)
                        raise KeyboardInterrupt  # as whatever ends the process there
                    with mock.patch.object(spend, "LEDGER", self.root / f"ledger-{number}-{after}" / "ledger.jsonl"), mock.patch.object(
                            surroundings, "private", lambda *given: []):
                        def first() -> Path:
                            run = start.lay(place, packed)
                            start.settle(place, packed, run, Opens(), fakes.Clock())
                            return run
                        with mock.patch.object(owner, name, dies):
                            self.assertRaises(KeyboardInterrupt, first)
                        self.assertEqual((place / "run" / "run.json").exists(), file == "run.json" and after)
                        run = first()
                        self.assertEqual(check.load(run / "run.json"), {"run": "trial", "units": ["M1-1/unit", "M4-1/unit"], "carry": False})
                        self.assertEqual(play.listing("trial")[1]["card"], "Card 7")
                        self.assertFalse((run / "try").exists())
                        for one in ("M1-1", "M4-1"):
                            play.read(run / one / "unit" / "unit.json")
                        conduct.Conductor(run)
                        (run / "M1-1" / "unit" / "evidence").mkdir()  # it has played: no later start makes it anew
                        before = surroundings.contents(run)
                        self.assertEqual((first(), surroundings.contents(run)), (run, before))

    def test_what_the_first_look_at_the_program_finds_costs_no_unit(self) -> None:
        """The program does not run here, or not as it has to: no unit begins, nothing is sealed, and the same command tries again. The card is the one that
        the program's log names, and not the one that the screen hangs on."""
        with self.light():
            place = self.made("tries", units=self.UNITS)
        packed = check.load(place / "driver" / "packed.json")
        with mock.patch.object(spend, "LEDGER", self.root / "ledger-tries" / "ledger.jsonl"), mock.patch.object(surroundings, "private", lambda *given: []):
            run = start.lay(place, packed)
            for change, words in (({"dies": 3221225781}, "crash.*ended by itself with code 3221225781"), ({"found": []}, "no answer from the program"),
                                  ({"language": 0x0809}, "wrong keyboard"), ({"log": "Godot Engine v4\n"}, "does not name its graphics card"), ({"said": {"sample": True}}, "sample data"),
                                  ({"said": {"services": []}}, "missing service"), ({"other": {"dpi": 144}}, r"wrong size.*another screen than the main one \(dpi\)"),
                                  ({"closes": 3}, "did not close in good order, with code 3"), ({"small": (1600, 900)}, "wrong size")):
                with self.subTest(words):
                    api = Opens(**change)
                    self.assertRaisesRegex(Stop, words, start.settle, place, packed, run, api, fakes.Clock())
                    self.assertIsNotNone(api.exit, "the program was left open")
                    self.assertEqual(((run / "run.json").exists(), spend.Ledger().marked("trial.program")[0], (place / "program" / play.NAMED).exists()), (False, 0, False))
                    self.assertRaises(FileNotFoundError, conduct.Conductor, run)
            with mock.patch.object(spend, "FORMAL", (*spend.FORMAL, "trial")), mock.patch.object(start, "tried", lambda *given: "Card 7"):
                self.assertRaisesRegex(Stop, "draws with Card 7 and not with the RTX 4070.*High performance", start.settle, place, packed, run, Opens(), fakes.Clock())
            api = Opens()
            start.settle(place, packed, run, api, fakes.Clock())
            listed = play.listing("trial")[1]
            self.assertEqual((listed["card"], api.screen()["card"], listed["screen"]), ("Card 7", fakes.CARD, fakes.SCREEN))
            self.assertEqual(len(conduct.Conductor(run).units), 2)
            self.assertFalse((run / "try").exists())
            self.assertFalse(list(run.glob("*/worlds/*")), "the unit's own world was touched")

    def test_a_judge_of_another_kernel_is_refused_before_anything_begins(self) -> None:
        """It would find that out itself, after thirty hours. So the folder is not made with it, and at the first start the program is not even opened."""
        good = fakes.host()
        source = (facts.KERNEL / "src" / "compose.rs").read_bytes()
        version = fakes.BUILT.encode()
        self.assertEqual((good.count(source), good.count(version)), (1, 1))
        others = {"compose.rs": good.replace(source, source[:-1] + b" \n"), "version": good.replace(version, version.replace(b" 0.", b" 1.")), "no judge at all": b"MZ"}
        for name, data in others.items():
            with self.subTest(name), self.light():
                judge = self.root / "other-judge.exe"
                judge.write_bytes(data)
                self.assertRaisesRegex(Stop, "wrong identity.*the judge was built from another kernel", pack.make, self.root / "pair", "trial", self.program, self.starts,
                                       self.root / "claude.exe", judge, units=self.UNITS)
                self.assertFalse((self.root / "pair").exists())
        with self.light():
            place = self.made("pair", units=self.UNITS)
        packed, judge = check.load(place / "driver" / "packed.json"), place / "judge" / "c600-k2-judge.exe"
        with mock.patch.object(spend, "LEDGER", self.root / "ledger-pair" / "ledger.jsonl"), mock.patch.object(surroundings, "private", lambda *given: []):
            run = start.lay(place, packed)
            for name, data in others.items():
                with self.subTest("the first start", other=name):
                    judge.write_bytes(data)
                    with mock.patch.object(start, "tried", side_effect=AssertionError("the program was opened")):
                        self.assertRaisesRegex(Stop, "wrong identity.*the judge was built from another kernel", start.settle, place, packed, run, Opens(), fakes.Clock())
                    self.assertEqual(((run / "run.json").exists(), spend.Ledger().marked("trial.program")[0], (place / "program" / play.NAMED).exists()), (False, 0, False))
            judge.write_bytes(good)
            start.settle(place, packed, run, Opens(), fakes.Clock())
            listed = play.listing("trial")[1]
            self.assertEqual(listed["judge"], {"digest": record.sha(good), "kernel": listed["facts"]["kernel"]})
            (run / "M1-1" / "unit" / "evidence").mkdir()
            (run / "M1-1" / "unit" / "evidence" / "log-1.jsonl").write_text('{"kind": "result", "class": "finished", "reason": "finish", "stops_run": false}\n', encoding="utf-8")
            with mock.patch.object(judge_runs, "verdict", return_value=(True, "Passed")) as verdict, mock.patch("builtins.print") as said:
                judge.write_bytes(good + b" ")  # of the same kernel, and another judge than the one that was sealed
                self.assertRaisesRegex(Stop, "wrong identity.*the judge is not the one that was sealed", start.judged, place, run)
                judge.write_bytes(good)
                with mock.patch.object(judge_runs, "fits", side_effect=Stop("fixture", "Cannot read assets/manifest.json")):  # it says nothing of a unit then
                    self.assertFalse(start.judged(place, run))
                self.assertIn("does not work on this machine", said.call_args.args[0])
                verdict.assert_not_called()
                self.assertFalse(start.judged(place, run))  # M4-1 has no end yet
                self.assertEqual([one.args[0] for one in said.call_args_list[-2:]], ["M1-1: Passed", "M4-1: has no end yet"])

    def test_the_judge_reads_the_solves_of_the_program_when_the_folder_is_packed(self) -> None:
        """Both that each build holds, told what the program is by its own files. Of the second it can prove the menu, and not where its first step comes from."""
        found, asked, answers = facts.read(self.program), [], []

        def run(command: list[str], **more) -> object:
            expect = check.load(Path(command[4]))
            asked.append((command[:2] + command[3:4], expect, (Path(command[2]) / "journal").read_bytes(), Path(command[2]).is_relative_to(self.program), more["timeout"]))
            code = answers.pop(0)
            if isinstance(code, BaseException):
                raise code
            return SimpleNamespace(returncode=code, stderr="wrong kernel identity\n", stdout="")
        with mock.patch.object(judge_runs.subprocess, "run", run):
            for answers[:] in ([0, 0], [0, 4]):
                FITS(Path("judge.exe"), self.program, found)
            for answers[:] in ([2], [4], [3221225781], [0, 2], [0, 1], [OSError("no such program")], [subprocess.TimeoutExpired("judge.exe", 1)]):
                with self.subTest(answers=list(answers)):
                    self.assertRaisesRegex(Stop, "fixture.*the judge cannot read a solve of this program", FITS, Path("judge.exe"), self.program, found)
        for number, puzzle in enumerate(("jumble-off", "jumble-on")):
            command, expect, journal, inside, patience = asked[number]
            real = (self.program / "build" / facts.build_product.fixture_session(puzzle) / "journal").read_bytes()
            self.assertEqual((command, journal, inside, patience > 60), (["judge.exe", "replay", "--expect"], real, False, True))
            solve = private_record.solve(real)
            self.assertEqual(expect, {name: solve[name] for name in ("last", "length", "frames", "genesis", "session")} | {name: found[name] for name in ("identity", "kernel", "jumble")})

    def test_the_folder_holds_what_the_judge_reads(self) -> None:
        """Beside it, because the checkout that it was built in does not go along."""
        listed = check.load(check.ROOT / "assets" / "manifest.json")["files"]
        self.assertGreater(len(listed), 10)
        for name in (*listed, "assets/manifest.json", "research/jumbling/fixtures/wj-I_a.json"):
            self.assertEqual((self.packed / "judge" / name).read_bytes(), (check.ROOT / name).read_bytes(), name)

    def test_a_short_unit_that_its_surroundings_ended_is_laid_out_once_more(self) -> None:
        with self.light():
            place = self.made("again", units=self.UNITS)
        packed = check.load(place / "driver" / "packed.json")

        def ends(name: str, kind: str, reason: str) -> None:
            folder = run / name / "unit" / "evidence"
            folder.mkdir(exist_ok=True)
            (folder / "log-1.jsonl").write_text(json.dumps({"kind": "result", "class": kind, "reason": reason, "stops_run": False}) + "\n", encoding="utf-8")
        with mock.patch.object(spend, "LEDGER", self.root / "ledger-again" / "ledger.jsonl"), mock.patch.object(surroundings, "private", lambda *given: []):
            run = start.lay(place, packed)
            start.settle(place, packed, run, Opens(), fakes.Clock())
            for name in ("M1-1", "M2-1", "../M1-1"):  # it has no end yet, or is no unit
                self.assertRaisesRegex(Stop, "no short unit of this run that its surroundings ended", start.again, place, run, name)
            for kind, reason in (("finished", "finish"), ("solver", "minutes used up"), ("product", "crash")):
                ends("M1-1", kind, reason)
                self.assertRaisesRegex(Stop, "no short unit of this run that its surroundings ended", start.again, place, run, "M1-1")
            ends("M1-1", "infrastructure", "no reply")
            with mock.patch.object(spend, "replaced", side_effect=KeyboardInterrupt):  # killed before the run knows it
                self.assertRaises(KeyboardInterrupt, start.again, place, run, "M1-1")
            self.assertEqual(check.load(run / "run.json")["units"], ["M1-1/unit", "M4-1/unit"])
            self.assertEqual(start.again(place, run, "M1-1"), "M1-2")
            self.assertEqual(check.load(run / "run.json")["units"], ["M1-1/unit", "M1-2/unit", "M4-1/unit"])
            first, second = (check.load(run / name / "unit" / "unit.json") for name in ("M1-1", "M1-2"))
            self.assertEqual((second["unit"], second["safe"], first["safe"]), ("trial/M1/2", False, False))
            self.assertTrue((run / "M1-1" / "unit" / "evidence" / "log-1.jsonl").is_file())
            said = []

            def plays(path: Path, way: str, back_at: float | None) -> dict:
                ends(path.parts[-3], "finished" if path.parts[-3] == "M1-2" else "driver", "finish")
                return {"class": "finished", "reason": "finish", "used": {}}
            self.assertEqual(conduct.Conductor(run, plays, fakes.Clock(), said.append).play(), "over")
            self.assertIn("neither the solver nor the program ended M4-1.", said[-1])  # M1-1 was played again
            with mock.patch.object(judge_runs, "verdict", lambda folder, *given: (folder.parent.name != "M1-1", "what the judge says")), mock.patch("builtins.print") as told:
                self.assertFalse(start.judged(place, run))
            self.assertEqual([one.args[0] for one in told.call_args_list], [
                "M1-1: what the judge says - ended by the surroundings, played again as M1-2", "M1-2: what the judge says", "M4-1: what the judge says - ended by the surroundings"])

    def test_no_text_of_this_machine_and_no_open_limit_gets_in(self) -> None:
        planted = self.root / "planted"
        shutil.copytree(self.starts, planted)
        (planted / "M1" / "session" / "note.txt").write_text(f"made in {self.root}", encoding="utf-8")
        record_ = check.load(planted / "M1.json") | {"files_digest": fixtures.digest(planted / "M1")}
        (planted / "M1.json").write_text(json.dumps(record_), encoding="utf-8")
        with self.light(), mock.patch.object(type(self), "starts", planted):
            self.assertRaisesRegex(Stop, "private text in reach", self.made, "with-a-path", units=self.UNITS)
        self.assertFalse((self.root / "with-a-path").exists())
        self.assertRaisesRegex(Stop, "has not decided the limits of EJ and ES", self.made, "open", run="run2")
        self.assertFalse((self.root / "open").exists())

    def test_the_units_of_run_2(self) -> None:
        """Each short task once in each mode, then the two long ones. With limits for these the folder holds their own start states and no hidden one."""
        units = pack.units_of("run2")
        self.assertEqual(len(units), 24)
        self.assertEqual({(one["task"], one["safe"]) for one in units[:22]}, {(f"M{number}", safe) for number in range(1, 12) for safe in (False, True)})
        self.assertEqual([one["task"] for one in units[22:]], ["ES", "EJ"])
        self.assertEqual([one["task"] for one in units[:11] if one["safe"]], sorted(unit.SAFE, key=lambda name: int(name[1:])))
        real = check.load_long

        def decided(*given, **more):
            doc = real(*given, **more)
            return doc | {"tasks": [task | {"limits": {"decisions": 9, "actions": 9, "minutes": 9}} for task in doc["tasks"]]}
        with self.light(), mock.patch.object(check, "load_long", decided):
            place = self.made("long", run="run2", units=[one for one in units if one["task"] in ("M4", "ES", "EJ")])
        self.assertEqual(sorted(path.name for path in (place / "starts").iterdir()), ["EJ4", "EJ4.json", "ES", "ES.json", "M4", "M4.json"])
        self.assertTrue(check.load(place / "driver" / "packed.json")["carry"])


if __name__ == "__main__":
    unittest.main()
