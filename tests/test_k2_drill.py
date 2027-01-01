"""The fault drill of K2's long units (k2_drill.py) in its short form, for each pull request: about two minutes.

One case for each kind of place and each kind of fault, the named cases that stand for a repair of the driver, and the test of the drill itself: for
each of its checks a fault is planted that this check has to see, and it has to be red. Most are planted in what a run without a fault has left (the
files and what the fakes saw), and some in the driver, for a whole run. The whole drill: python -B tests/k2_drill.py. Standard library only.
"""
from __future__ import annotations

import copy
import errno
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import k2_drill as drill  # noqa: E402  (it puts the driver's folder on the path)
import driver  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import window  # noqa: E402

NAMED = ("slow-reply-after-the-quota", "no-result-after-a-silent-reply", "a-rest-after-a-silent-reply", "a-changed-world-and-a-death-before-the-start",
         "ctrl-c-in-the-last-look", "long-paths", "938-head-in-place", "1272+1374-death-then-an-action-without-a-row",
         "a-death-between-the-reply-and-the-decision", "a-program-that-hangs-while-it-closes", "half-a-row-and-no-room", "a-window-that-hangs-for-two-minutes",
         "a-program-that-is-dead-at-the-next-start-too", "silent-clients-in-a-row", "a-changed-file-after-a-death",
         "a-program-that-closes-by-itself", "a-file-that-turned-up-and-a-death", "a-turn-of-three-hours")


def tearDownModule() -> None:
    drill.away(drill.made())


class Case(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.drill = drill.Drill()  # a run without a fault, which has to be whole
        cls.addClassCleanup(cls.drill.close)


class Short(Case):
    def test_every_kind_of_place_and_of_fault_once(self) -> None:
        kinds = {place.kind for place in self.drill.places}
        self.assertEqual(kinds, {*drill.KINDS} - {"api"} - ({"file_copy"} if drill.REAL.copy is None else set()))
        left, cases = {*kinds, *drill.FAULTS}, []
        while left:  # the later the sitting of a fault is, the shorter is the run
            place, fault = max(self.drill.cases, key=lambda case: (len({case[0].kind, case[1]} & left), case[0].number))
            self.assertTrue({place.kind, fault} & left, left)
            left -= {place.kind, fault}
            cases.append((place, fault))
        for place, fault in cases:
            with self.subTest(place=str(place), fault=fault):
                self.assertEqual(self.drill.single(place, fault).found, [])

    def test_a_pair(self) -> None:
        run = self.drill.pair(0)
        self.assertEqual(run.found, [])
        self.assertTrue(all(fault.place for fault in run.faults))
        self.assertGreater(run.faults[1].place.sitting, run.faults[0].place.sitting)

    def test_a_client_whose_line_breaks_is_gone(self) -> None:
        """The threads of serve.client itself, which the drill's client does without: an error of the system on the client's output ends the wait."""
        class Broken(io.BytesIO):
            def __next__(self):
                raise OSError(errno.EIO, "the pipe is broken")
        process = SimpleNamespace(stdin=io.BytesIO(), stdout=Broken(), wait=lambda timeout: 0)
        job = SimpleNamespace(start=lambda *given, **more: process, end=lambda: None)
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(serve, "Job", lambda: job), \
                serve.client(["claude.exe"], {}, Path(folder), driver.tools(True), "A prompt.", lambda *given, **more: None) as talk:
            self.assertEqual(talk.inbox.get(timeout=10)[0], "gone")

    def test_a_ledger_whose_last_line_was_cut_off(self) -> None:
        """A process died in its last line. The head names the one before, so nobody has gone on from it, and the next one writes it anew."""
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(spend, "LEDGER", Path(folder) / "ledger.jsonl"):
            ledger = spend.Ledger()
            ledger.create()
            whole = ledger.path.read_bytes()
            ledger.path.write_bytes(whole + b'{"kind":"mar')
            with self.assertRaisesRegex(spend.Damaged, "cut off"):
                ledger._read(repair=False)
            self.assertEqual(ledger._read().records, 1)
            self.assertEqual(ledger.path.read_bytes(), whole)
            for data, words in ((whole[:-1], "cut off"), (whole + whole + b"{", "cut off"), (whole.replace(b"open", b"opem") + b"{", "changed")):
                ledger.path.write_bytes(data)
                with self.subTest(data), self.assertRaisesRegex(spend.Damaged, words):
                    ledger._read()
                self.assertEqual(ledger.path.read_bytes(), data)  # what is damaged stays as it is

    def test_a_line_that_the_disk_does_not_take(self) -> None:
        """Half of it is there and then no room: it is written again in time, or cut off again, now or before the next line."""
        class Full(io.FileIO):
            def write(self, data):
                super().write(data[:len(data) // 2])
                raise OSError(errno.ENOSPC, "no room")
        now, lasts = [0.0], [0.0]
        clock = SimpleNamespace(monotonic=lambda: now[0], sleep=lambda seconds: now.__setitem__(0, now[0] + seconds))

        def opened(path, mode, buffering=-1):
            broken = now[0] < lasts[0]
            if broken and mode == "rb+" and hard:
                raise OSError(errno.EIO, "the system says no")
            return Full(path, mode) if broken and mode != "rb+" else io.open(path, mode, buffering)
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(spend, "time", clock), mock.patch.object(spend, "open", opened, create=True):
            for hard in (False, True):
                path = Path(folder) / f"log-{hard}"
                tail = spend.Tail(path, 0, spend.Damaged("somebody else wrote"))
                lasts[0] = now[0] + 4 * spend.BUSY_SECONDS
                self.assertRaises(OSError, tail.append, b"none\n")
                self.assertEqual(path.exists(), hard)  # an empty file would say that a line was lost
                now[0] = lasts[0]
                tail.append(b"one\n")
                lasts[0] = now[0] + spend.BUSY_SECONDS / 2
                tail.append(b"two\n")
                lasts[0] = now[0] + 4 * spend.BUSY_SECONDS
                with self.subTest(hard=hard), self.assertRaises(OSError):
                    tail.append(b"three\n")
                self.assertEqual(path.read_bytes(), b"one\ntwo\n" + b"thr" * hard)
                now[0] = lasts[0]
                tail.append(b"four\n")
                self.assertEqual(path.read_bytes(), b"one\ntwo\nfour\n")
                path.write_bytes(path.read_bytes() + b"five\n")
                with self.assertRaisesRegex(spend.Damaged, "somebody else"):
                    tail.append(b"six\n")

    def test_a_clock_that_leaves_out_the_time_in_which_the_driver_stood(self) -> None:
        now = [100.0]
        clock = driver.Steady(SimpleNamespace(monotonic=lambda: now[0], sleep=lambda seconds: now.__setitem__(0, now[0] + seconds + late[0]), time=lambda: 5))
        late = [0.0]
        self.assertEqual((clock.monotonic(), clock.time()), (100.0, 5))
        now[0] += driver.STOOD  # as long as this it may be anything
        clock.sleep(300)  # what was asked for is no loss, however long it is
        self.assertEqual((clock.monotonic(), clock.stood), (460.0, 0.0))
        late[0] = 3600.0
        clock.sleep(1)
        now[0] += 61
        self.assertEqual((clock.monotonic(), clock.stood), (461.0, 3661.0))

    def test_the_count_of_starts_in_a_row(self) -> None:
        def start(decisions: int = 0, made: int = 0, reason: str = "no reply") -> dict:
            tally, unit = play.Tally(Path(folder)), SimpleNamespace(since=decisions, used={"decisions": decisions + made})
            tally.of(unit)
            self.assertEqual((unit.starts, unit.fell), (tally.starts, tally.fell))
            return tally.told({"class": "paused", "reason": reason, "also": [], "stops_run": False}) | {"fell": unit.fell}
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual([start()["stops_run"] for _ in range(driver.STARTS + 1)], [False] * (driver.STARTS - 1) + [True] * 2)
            self.assertNotIn("starts", start(made=1))  # it did something
            self.assertEqual(start(1)["starts"], 1)
            self.assertFalse(start(1, reason="crash")["fell"])
            self.assertTrue(start(1)["fell"])
            self.assertFalse(start(1)["fell"])
            for data in (b"", b"[]", b'{"starts": 1}'):  # nobody knows how many there were
                (Path(folder) / "starts.json").write_bytes(data)
                with self.subTest(data):
                    self.assertTrue(start(1)["stops_run"])

    def test_the_four_ends(self) -> None:
        """The driver's table of them and the drill's, which was written down for itself."""
        self.assertEqual({reason for reasons in drill.MAY_END.values() for reason in reasons} - {"Damaged", "incomplete evidence"},
                         driver.OVER - {"two replies without a call"})
        self.assertEqual([reason for reason in drill.QUIET if driver.REASONS[reason][1]], ["interrupted"])
        self.assertEqual(drill.MOST_IDLE, driver.STARTS)

    def test_the_files_of_the_private_record_are_places_too(self) -> None:
        self.assertLessEqual({"stream", "choices", "ends", "log", "ledger", "head"}, {place.target for place in self.drill.places})

    def test_a_file_that_another_program_really_holds_is_waited_for(self) -> None:
        """A virus scanner that opens a new file is no fault of the case, and the drill's clock does not pass for it."""
        real, held = drill.REAL.replace, []

        def replaced(of, to) -> None:
            if not held:
                held.append(drill.REAL.monotonic() + 0.3)
            if drill.REAL.monotonic() < held[0]:
                raise PermissionError(errno.EACCES, "another program holds it", str(to))
            real(of, to)
        with mock.patch.object(drill.REAL, "replace", replaced):
            run = self.drill.run()
        self.assertTrue(held)
        self.assertEqual((run.found, len(run.state.sittings)), ([], len(self.drill.base.state.sittings)))

    def test_the_named_cases(self) -> None:
        for name in NAMED:
            with self.subTest(name):
                self.assertEqual(drill.NAMED[name](self.drill).found, [])


class Carried(unittest.TestCase):
    """The same unit when the subscription's quota ends in the middle, and it goes on over the API until that is there again."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.drill = drill.Drill(carry=True)
        cls.addClassCleanup(cls.drill.close)

    def test_every_fault_of_the_api_once_and_the_ends_of_the_quota(self) -> None:
        left = {(place.op, fault) for place, fault in self.drill.cases if place.kind == "api"}
        self.assertEqual(left, {(op, fault) for op, faults in drill.API.items() for fault in faults})
        left = {fault for _, fault in left} | {"quota", "near"}
        for place, fault in reversed(self.drill.cases):  # the later the sitting of a fault is, the shorter is the run
            if fault in left and (place.kind == "api" or fault in ("quota", "near")):
                left.discard(fault)
                with self.subTest(place=str(place), fault=fault):
                    self.assertEqual(self.drill.single(place, fault).found, [])
        self.assertEqual(left, set())

    def test_the_named_cases(self) -> None:
        for name in ("no-key", "the-cap-of-the-unit", "the-quota-ends-twice"):
            with self.subTest(name):
                self.assertEqual(drill.CARRIED_NAMED[name](self.drill).found, [])


class Red(Case):
    """Each check of the drill sees the fault that it is there for."""

    def red(self, run: drill.Run, check, words: str = "") -> None:
        found = list(check(run))
        self.assertTrue(found, f"{check.__name__} saw nothing")
        self.assertIn(words, " | ".join(found))

    def planted(self) -> drill.Run:
        """The run without a fault, to be changed: its files, its rows and what the fakes saw."""
        run = copy.copy(self.drill.base)
        run.state, run.rows, run.damaged = copy.deepcopy(run.state), copy.deepcopy(run.rows), []
        self.assertEqual([what for check in drill.CHECKS for what in check(run)], [])
        return run

    def rows(self, run: drill.Run, kind: str, part: str = "evidence") -> list[dict]:
        return [row for row in run.rows[part] if row["kind"] == kind]

    def lose(self, run: drill.Run, row: dict, part: str = "evidence") -> None:
        """This row is not there, and nothing else shows it."""
        at = run.rows[part].index(row)
        del run.rows[part][at]
        for sitting in run.state.sittings:
            of, to = sitting.rows.get(part, (0, 0))
            sitting.rows[part] = of - (of > at), to - (to > at)

    def test_an_action_done_twice_of_each_kind(self) -> None:
        kinds = set()
        for number, row in enumerate(self.rows(self.planted(), "input")):
            run, action = self.planted(), row["action"]
            events = drill.events_of(action)
            kinds.add(action["do"] + "+" * bool(action.get("with")))
            with self.subTest(action):
                if events:  # the window got it twice, and the row says once
                    went = [(sitting.seen, at, how) for sitting in run.state.sittings for at, (what, part, how) in enumerate(sitting.seen)
                            if (what, part) == ("event", "evidence")]
                    seen, at, _ = next(went[one] for one in range(len(went)) if [how for _, _, how in went[one:one + len(events)]] == events)
                    seen[at:at] = [("event", "evidence", event) for event in events]
                    self.red(run, drill.actions)
                run, twice = self.planted(), self.rows(run, "input")[number]  # or there are two rows of it, and the solver asked once
                rows = run.rows["evidence"]
                at = next(at for at, one in enumerate(rows) if one["n"] == twice["n"])
                rows[at:at] = copy.deepcopy(rows[at:at + 2])
                for sitting in run.state.sittings:
                    of, to = sitting.rows.get("evidence", (0, 0))
                    sitting.rows["evidence"] = of + 2 * (of > at), to + 2 * (to > at)
                self.red(run, drill.actions, "the solver had asked for")
                self.red(run, drill.decisions, "it counted")
        self.assertEqual(kinds, {"press", "press+", "hold", "drag", "release", "type", "wait", "move", "click", "scroll"})

    def test_an_action_that_nobody_did(self) -> None:
        run = self.planted()
        seen = run.state.sittings[0].seen
        seen.remove(next(one for one in seen if one[0] == "event" and one[1] == "evidence"))
        self.red(run, drill.actions, "the window got")
        for kind, words in (("input", "nobody asked for"), ("became", "no row tells of"), ("left out", "nobody did")):
            run = self.planted()
            row = self.rows(run, kind)[-1]
            self.lose(run, row)
            with self.subTest(kind):
                self.assertTrue(list(drill.actions(run)))
        run = self.planted()
        self.rows(run, "became")[0]["outcome"] = driver.NOTHING
        self.red(run, drill.actions, "calls")
        run = self.planted()
        self.rows(run, "began")[1]["unknown"] = 7
        self.red(run, drill.actions, "without a fate")

    def test_a_decision_too_many_or_too_few(self) -> None:
        run = self.planted()
        self.rows(run, "result")[-1]["used"]["decisions"] += 1
        self.red(run, drill.decisions, "it counted")
        run = self.planted()
        self.lose(run, self.rows(run, "reply")[3])
        self.red(run, drill.decisions, "were its decisions")
        run = self.planted()
        decision = self.rows(run, "decision")[4]
        decision["reply"] = self.rows(run, "decision")[3]["reply"]
        self.red(run, drill.decisions, "was 2 decisions")
        run = self.planted()
        run.limits = run.limits | {"actions": 13}
        self.red(run, drill.decisions, "14 actions of 13")

    def test_time_that_is_not_true(self) -> None:
        for number, seconds in ((0, 60), (1, 60), (2, -1)):
            run = self.planted()
            of, to = run.state.sittings[number].rows["evidence"]
            for row in run.rows["evidence"][of:to]:
                row["active"] += seconds
            self.red(run, drill.minutes, f"sitting {number + 1}")

    def test_each_text_and_picture_that_is_another(self) -> None:
        run = self.planted()
        told = [number for number, row in enumerate(run.rows["evidence"]) if row["kind"] in ("told", "question")]
        self.assertGreater(len(told), 15)
        for number in told:
            for change in (lambda text: text[:-1], lambda text: "x" + text, lambda text: text.replace("1", "2").replace("Left", "left")):
                run = self.planted()
                row = run.rows["evidence"][number]
                before, row["text"] = row["text"], change(row["text"])
                if before != row["text"]:
                    if row["kind"] == "question":  # the message is held against solver_prompt.md itself
                        for sitting in run.state.sittings:
                            for what, _, how in sitting.seen:
                                if what == "given" and how["text"] == before:
                                    how["text"] = row["text"]
                    self.red(run, drill.texts)
        for name, value in (("text", "Another word."), ("prompt", "Do something."), ("refused", None), ("how", "by post"), ("tag", 0)):
            run = self.planted()
            how = next(how for what, part, how in run.state.sittings[2].seen if what == "given" and part == "evidence" and how["pictures"])
            how[name] = value
            with self.subTest(name):
                self.red(run, drill.texts)
        run = self.planted()
        seen = run.state.sittings[2].seen
        pictures = [how for what, part, how in seen if what == "given" and part == "evidence" and how["pictures"]]
        pictures[2]["pictures"] = pictures[1]["pictures"]  # an old picture in the place of the new one
        self.red(run, drill.texts)
        run = self.planted()
        del seen[:]
        seen = run.state.sittings[1].seen
        seen.remove(next(one for one in seen if one[0] == "given" and one[1] == "evidence" and "Left:" in one[2]["text"]))
        self.red(run, drill.texts)

    def test_a_question_that_is_lost_or_asked_twice(self) -> None:
        run = self.planted()
        self.lose(run, self.rows(run, "question")[0])
        self.red(run, drill.questions, "asked about")
        run = self.planted()
        self.rows(run, "question")[2]["moment"] = self.rows(run, "question")[0]["moment"]
        self.red(run, drill.questions, "asked again")
        run = self.planted()
        self.rows(run, "answer")[0]["text"] = "I looked."
        self.red(run, drill.questions, "not the solver's")

    def test_a_lost_or_changed_row_of_the_evidence(self) -> None:
        def files(run: drill.Run, name: str, change) -> None:
            looks, data = run.state.files[name]
            run.state.files[name] = looks, change(data)
        last = "unit/evidence/log-3.jsonl"
        for name, change, words in (
                (last, lambda data: data[:data[:-1].rindex(b"\n") + 1], "other rows"),  # the last row
                (last, lambda data: data + b'{"before":', "not the one that play.py named"),
                ("spend/units/trial.EJ.1.evidence.json", lambda data: data.replace(b'"rows":', b'"rows":1'), "the mark names"),
                ("spend/ledger.jsonl", lambda data: data[:data[:-1].rindex(b"\n") + 1], "the ledger does not hold")):
            run = self.planted()
            files(run, name, change)
            with self.subTest(words):
                self.red(run, drill.evidence, words)
        run = self.planted()
        files(run, last, lambda data: b"\n".join(data.split(b"\n")[:4] + data.split(b"\n")[5:]))
        with self.assertRaisesRegex(ValueError, "does not follow"):
            list(drill.evidence(run))

    def test_a_log_that_no_judge_reads(self) -> None:
        run = self.planted()
        run.state.files["unit/evidence/log-4.jsonl"] = 0, b""
        self.red(run, drill.evidence, "log-4.jsonl is empty")

    def test_a_finished_unit_that_the_judge_would_refuse(self) -> None:
        """Its record is open, has another segment or another count, or lacks an end that no row tells of; or a row names one that nobody can read."""
        def named(run: drill.Run, file: str) -> str:
            return next(name for name in run.state.files if name.startswith("rec/trial.EJ.1.evidence-1-") and name.endswith(f"/{file}.jsonl"))

        def ends(change) -> drill.Run:
            """The ends say something else, and the seal fits them."""
            run, name = self.planted(), "unit/evidence/ends-1.json"
            there = json.loads(run.state.files[name][1])
            change(there["launches"])
            run.state.files[name] = 0, json.dumps(there).encode()
            self.rows(run, "record")[-1]["files"]["ends"] = [len(run.state.files[name][1]), drill.digest_of(run.state.files[name][1])]
            return run
        for change, words in ((lambda all_: all_[0].update(exit=None), "another end in the stream"), (lambda all_: all_[1]["works"].update(dispatch=None), "nobody says"),
                              (lambda all_: all_.pop(), "the stream has the launches"), (lambda all_: all_[0]["producers"]["host"].update(rows=1), "count other rows")):
            with self.subTest(words):
                self.red(ends(change), drill.private, words)
        run = self.planted()
        run.state.sittings[-1].answer["record"] = "open"
        self.red(run, drill.private, "its private record is 'open'")
        run = self.planted()
        self.lose(run, self.rows(run, "opening")[0])
        self.red(run, drill.private, "the stream has the launches")
        run = self.planted()
        run.state.files[named(run, "stream").replace("evidence-1-", "evidence-2-")] = run.state.files[named(run, "stream")]
        self.red(run, drill.private, "has the segments [1, 2]")
        run = self.planted()
        self.rows(run, "began")[1]["torn"] = [[4, "0" * 64]]
        self.red(run, drill.evidence, "names a row that nobody can read")

    def test_a_driver_that_mends_badly(self) -> None:
        """It says nothing of the launch whose end nobody saw, or it cuts off more than it has to. (A row of the evidence that it forgets is as if the
        driver had died before it: `Rows` in test_k2_run2.py holds that.)"""
        real = private_record.Record.closed
        tail = private_record.tail

        def greedy(data: bytes, since: int) -> tuple:
            bodies, whole = tail(data, since)
            return (bodies[:-1], data[:whole - 1].rfind(b"\n") + 1) if len(bodies) > 1 and bodies[-1]["from"] == "host" else (bodies, whole)
        for where, name, bad, words in ((private_record.Record, "closed", lambda *given: real(*given) | {"unseen": []}, "nobody says that the end of launch"),
                                        (private_record, "tail", greedy, "was kept and is another one now")):
            with self.subTest(name):
                dies = drill.Fault("die_after", where=lambda place: (place.part, place.sitting, place.op, place.target, place.phase.split(" ")[0]) == (
                    "task", 2, "write", "choices", "became"))
                self.assertIn(words, self.runs(lambda run: [mock.patch.object(where, name, bad)], dies, sitting=2))

    def test_a_lost_or_changed_row_of_the_private_record(self) -> None:
        for file in ("stream", "choices"):
            for number, change in enumerate((lambda lines: lines[:-2] + lines[-1:], lambda lines: lines[:3] + lines[4:])):
                run = self.planted()
                name = next(name for name in run.state.files if name.startswith("rec/trial.EJ.1.evidence-1-") and name.endswith(f"{file}.jsonl"))
                run.state.files[name] = 0, b"\n".join(change(run.state.files[name][1].split(b"\n")))
                with self.subTest(file=file, number=number):
                    if (file, number) != ("stream", 0):  # that is the driver's own last row, and only its seal tells of it
                        self.red(run, drill.private)
                    self.red(run, drill.evidence, f"sealed another {file}")

    def test_a_start_without_a_row_and_an_end_that_is_not_told(self) -> None:
        run = self.planted()
        run.state.sittings[1].seen.append(("start", "evidence", "world"))
        self.red(run, drill.starts, "started 2 times")
        for name, value, words in (("reason", "crash", "was told as"), ("class", "solver", "was told as"), ("used", {}, "was told as"), ("head", None, "nobody could write")):
            run = self.planted()
            run.state.sittings[2].answer[name] = value
            with self.subTest(name):
                self.red(run, drill.answers, words)
        run = self.planted()
        run.state.sittings[0].left = ["Shift is down"]
        self.red(run, drill.answers, "Shift is down")
        run = self.planted()
        run.state.sittings[0].answer = {"class": "not begun", "reason": "PermissionError", "stops_run": True}
        self.red(run, drill.answers, "did not begin")

    def test_an_entry_that_broke_off_after_a_death_and_does_not_say_how(self) -> None:
        """The log of the task has a row of that sitting too, and it is none of the end."""
        name = "a-death-and-then-an-entry-that-breaks-off"
        run = drill.NAMED[name](self.drill)
        self.assertEqual(run.found, [])
        self.assertEqual([[row["kind"] for row in rows] for number, _, rows, _ in run.slices("evidence") if number == 2], [["found"]])
        self.lose(run, self.rows(run, "result", "entry-2")[-1], "entry-2")
        self.red(run, drill.answers, "entry-2 has no result of it")

    def test_an_end_that_no_row_of_the_table_allows(self) -> None:
        run = self.planted()
        run.state.sittings[2].answer["reason"] = "damaged evidence"
        self.red(run, drill.ended, "the unit ended with")
        run = self.planted()
        run.bare, run.error = ["KeyError"], "it hangs"
        self.red(run, drill.ended, "it hangs | an error of Python")

    def test_a_private_text(self) -> None:
        for text, name in ((drill.KEY, "unit/evidence/log-1.jsonl"), (drill.SECRET, "worlds/world/session/journal"), (drill.USER, "spend/ledger.jsonl"),
                           (Path.home().as_posix(), "unit/evidence/log-2.jsonl")):
            run = self.planted()
            run.state.files[name] = 0, run.state.files[name][1] + text.encode()
            with self.subTest(text):
                self.red(run, drill.leaks, "holds a")
        run = self.planted()
        run.state.sittings[0].answer["note"] = drill.KEY
        self.red(run, drill.leaks, "an answer or a message")

    # -- faults of the driver, for a whole run --

    def runs(self, plant, *faults: drill.Fault, sitting: int = 3) -> str:
        """What the drill says of a driver with these patches, which are made when its own are in force."""
        run = self.drill.run(*faults, sitting=sitting, plant=plant)
        self.assertTrue(run.found)
        return " | ".join(run.found)

    def test_a_driver_that_does_an_action_twice(self) -> None:
        def plant(run):
            real = window.Window.do

            def twice(seat, action, until):
                said = real(seat, action, until)
                if action["do"] == "click":
                    sent, seat.sent = seat.sent, []
                    real(seat, action, until)
                    seat.sent = sent
                return said
            return [mock.patch.object(window.Window, "do", twice)]
        self.assertIn("actions: evidence, sitting 3", self.runs(plant))

    def test_a_driver_that_loses_a_row(self) -> None:
        def plant(run):
            real = record.Evidence.put
            return [mock.patch.object(record.Evidence, "put", lambda kept, kind, **fields: kept.before if kind == "left out" else real(kept, kind, **fields))]
        self.assertIn("actions: evidence, sitting 3: the solver goes on", self.runs(plant))

    def test_a_driver_that_tells_another_text(self) -> None:
        self.assertIn("texts: evidence, sitting 3", self.runs(lambda run: [mock.patch.object(driver, "UNSEEN", "")]))

        def forgets(run):
            real = driver.Unit.begin

            def begin(unit):
                unit.owed = False
                return real(unit)
            return [mock.patch.object(driver.Unit, "begin", begin)]
        self.assertIn("tells the solver", self.runs(forgets, drill.Fault("signal", where=drill.SILENT), sitting=1))

    def test_a_driver_that_changes_a_kept_file_after_the_last_sitting(self) -> None:
        def plant(run):
            real = play.both

            def changes(path, *given):
                result = real(path, *given)
                log = path.parent / "evidence" / "log-1.jsonl"
                log.write_bytes(log.read_bytes().replace(b'"told"', b'"TOLD"', 1))
                return result
            return [mock.patch.object(play, "both", changes)]
        self.assertIn("log-1.jsonl was kept and is another one now", self.runs(plant))

    def test_a_unit_that_cannot_go_on(self) -> None:
        self.assertIn("the unit ended with 'incomplete evidence'", self.runs(lambda run: [mock.patch.object(driver, "bereft", lambda was, kept: "it is gone")]))

    def test_a_driver_that_ends_a_unit_for_its_surroundings(self) -> None:
        silent = drill.Fault("silence", where=drill.when("task", 3, "init"))
        self.assertIn("the unit ended with 'no reply'", self.runs(lambda run: [mock.patch.object(driver, "OVER", driver.OVER | {"no reply"})], silent))

    def test_a_driver_that_counts_the_time_of_a_sleeping_machine(self) -> None:
        asleep = drill.Fault("late", where=drill.when("task", 1, "sleep", phase="became press U"))
        self.assertIn("the unit ended with 'minutes used up'", self.runs(lambda run: [mock.patch.object(play, "Steady", lambda clock: clock)], asleep, sitting=1))

    def test_a_driver_that_starts_again_and_again(self) -> None:
        silent = [drill.Fault("silence", where=drill.when("start", number, "start the client")) for number in range(1, drill.MOST_IDLE + 1)]
        self.assertIn("5 starts in a row did nothing", self.runs(lambda run: [
            mock.patch.object(where, "STARTS", 99) for where in (driver, play)], *silent, sitting=1))

    def test_a_driver_that_waits_for_ever(self) -> None:
        self.assertIn("it hangs", self.runs(lambda run: [mock.patch.object(serve, "STILL", 1e9), mock.patch.object(driver.Unit, "in_time", lambda unit: None)],
                                            drill.Fault("silence", where=drill.when("task", 3, "tool result"))))

    def test_a_fault_that_never_falls(self) -> None:
        self.assertIn("the fault never fell", self.runs(lambda run: [], drill.Fault("die_after", 10**6)))


if __name__ == "__main__":
    unittest.main()
