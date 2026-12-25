"""Packet acceptance tests for K2's fixed-charge time judge."""

from contextlib import redirect_stderr, redirect_stdout
from fractions import Fraction
from hashlib import sha256
from io import StringIO
import json
from pathlib import Path
import sys
import unittest
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.dont_write_bytecode = True
sys.path.insert(0, str(FOLDER))
import time_model as tm

TABLE = (FOLDER / "time_charges.json").read_bytes()


def digest(raw):
    return sha256(raw).hexdigest()


def dump(obj):
    return json.dumps(obj, separators=(",", ":")).encode("ascii")


def row(name, units=1, **extra):
    return {"class": name, "units": units, **extra}


def seal(body, count, newline=b"\n"):
    return body + dump({"rows": count, "sha256": digest(body)}) + newline


def record(*rows, newline=b"\n"):
    body = b"".join(dump({"n": n, **event}) + newline for n, event in enumerate(rows, 1))
    return seal(body, len(rows), newline)


def repetitions(name, seconds, count=5):
    return [row(name, seconds=seconds) for _ in range(count)]


def priced(**values):
    table = json.loads(TABLE)
    for name, value in values.items():
        table[name]["seconds"] = value
    return dump(table)


def judge(run, stretch, charges=TABLE, **kwargs):
    args = dict(run_sha256=digest(run), charges_sha256=digest(charges),
                commits=0, previews=0, script_starts=0)
    return tm.judge(run, stretch, charges, **(args | kwargs))


class TimeJudgeTest(unittest.TestCase):
    def test_j18_omissions_refused_against_drivers_digest(self):
        events = [row("point"), row("key_code", 300_001), row("wait", seconds=6), row("point")]
        run = record(*events)
        stretch = record(*repetitions("point", 1), *repetitions("key_code", 1), *repetitions("wait", 1))
        self.assertEqual(judge(run, stretch)["verdict"], "above")
        for index in (1, 3):
            with self.subTest(omitted_row=index):
                shortened = events[:index] + events[index + 1:]
                with self.assertRaisesRegex(ValueError, "run: SHA-256 mismatch"):
                    judge(record(*shortened), stretch, run_sha256=digest(run))
        hidden_beneath_wait = record(events[0], row("wait", seconds=7), events[3])
        with self.assertRaisesRegex(ValueError, "run: SHA-256 mismatch"):
            judge(hidden_beneath_wait, stretch, run_sha256=digest(run))
        with self.assertRaisesRegex(ValueError, "unknown class"):
            judge(record(row("excluded", reason="driver_pause")), stretch)

    def test_j19_drag_is_checked_per_individual_episode(self):
        charges = priced(drag=5)
        run = record(row("drag"))
        short = repetitions("drag", 1)
        individual = record(*short, row("drag", seconds=6))
        report = judge(run, individual, charges)
        self.assertEqual(report["verdict"], "not provable")
        self.assertIn("drag: a stretch row exceeded its charge", report["reasons"])
        self.assertEqual(report["stretch_longest_seconds"]["drag"], 6)
        grouped = record(*short[:4], row("drag", 2, seconds=7))
        with self.assertRaisesRegex(ValueError, "one unit per episode"):
            judge(run, grouped, charges)

    def test_j20_adjacent_thinking_rows_are_never_joined(self):
        charges = priced(debugging=3)
        run = record(row("debugging"), row("debugging"))
        individual = record(row("debugging", seconds=3), row("debugging", seconds=3))
        report = judge(run, individual, charges)
        self.assertEqual(report["verdict"], "within 100 hours")
        self.assertEqual(report["hours_by_class"]["debugging"], Fraction(6, 3600))
        self.assertEqual(report["stretch_longest_seconds"]["debugging"], 3)
        too_long = record(row("debugging", seconds=3), row("debugging", seconds=3),
                          row("debugging", seconds=5))
        self.assertEqual(judge(run, too_long, charges)["verdict"], "not provable")
        for event in (row("debugging", 2), row("debugging", orbit="O02", branch="failed"),
                      row("debugging", fragment=1), row("debugging", seconds=3)):
            with self.subTest(event=event), self.assertRaises(ValueError):
                judge(record(event), individual, charges)

    def test_j21_complete_table_needs_the_approved_digest(self):
        run = record(row("planning"))
        stretch = record(row("planning", seconds=5))
        report = judge(run, stretch)
        self.assertEqual(report["verdict"], "not provable")
        self.assertIn("planning: charge is unset", report["reasons"])
        self.assertIsNone(report["owner_hours"])
        filled = priced(planning=10)
        with self.assertRaisesRegex(ValueError, "charges: SHA-256 mismatch"):
            judge(run, stretch, filled, charges_sha256=digest(TABLE))
        with self.assertRaisesRegex(ValueError, "charges: SHA-256 mismatch"):
            judge(run, stretch, TABLE + b"\n", charges_sha256=digest(TABLE))
        self.assertEqual(judge(run, stretch, filled)["owner_hours"], Fraction(10, 3600))
        with self.assertRaisesRegex(ValueError, "wrong published charge"):
            judge(run, stretch, priced(key_prose=1))

    def test_j22_stretch_evidence_depends_only_on_used_classes(self):
        charges = priced(drag=5)
        short = record(*repetitions("point", 1, count=4), *repetitions("drag", 1))
        for events in ([row("point")], [row("point"), row("drag")]):
            report = judge(record(*events), short, charges)
            self.assertEqual(report["verdict"], "not provable")
            self.assertEqual(report["reasons"], ["point: stretch needs at least 5 rows"])
        points_only = record(*repetitions("point", 1))
        self.assertEqual(judge(record(row("point")), points_only, charges)["verdict"], "within 100 hours")
        with_drag = judge(record(row("point"), row("drag")), points_only, charges)
        self.assertEqual(with_drag["reasons"], ["drag: stretch needs at least 5 rows"])
        self.assertEqual(with_drag["verdict"], "not provable")

    def test_j23_fixed_charges_and_no_prediction(self):
        charges = priced(planning=180_000)
        stretch = record(row("planning", seconds=2), row("planning", seconds=9))
        report = judge(record(row("planning"), row("planning")), stretch, charges)
        self.assertEqual(report["verdict"], "within 100 hours")
        self.assertEqual(report["total_hours"], 100)
        self.assertEqual(report["owner_hours"], 100)
        self.assertEqual(report["label"], "played by an agent, timed by a model of a person")
        self.assertEqual(report["statement"], "This is a sum of charges with no predictive claim.")
        above = judge(record(row("planning"), row("planning"), row("planning")), stretch, charges)
        self.assertEqual(above["verdict"], "above")

    def test_journal_actions_count_rows_and_host_previews_are_charged_once(self):
        run = record(row("key_code", 4))
        stretch = record(*repetitions("key_code", 1), *repetitions("press", 1),
                         row(tm.PREVIEW, seconds=10))
        charges = priced(press=2, complicated_preview_inspection=12)
        with self.assertRaisesRegex(ValueError, "too few press or key rows"):
            judge(run, stretch, charges, commits=1, script_starts=1)
        for mentioned in (0, 3, 5):
            with self.subTest(preview_rows=mentioned):
                run = record(row("key_code", 4), row("press"), *[row(tm.PREVIEW) for _ in range(mentioned)])
                report = judge(run, stretch, charges, commits=1, previews=3, script_starts=1)
                self.assertEqual(report["verdict"], "within 100 hours")
                self.assertEqual(report["hours_by_class"][tm.PREVIEW], Fraction(36, 3600))
                self.assertEqual(report["owner_hours"], Fraction(38, 3600))
                self.assertEqual(report["host_counts"], {"commits": 1, "previews": 3, "script_starts": 1})
                self.assertEqual(report["input_digests"], {
                    "run": digest(run), "stretch": digest(stretch), "charges": digest(charges),
                    "host_counts": digest(b'{"commits":1,"previews":3,"script_starts":1}'),
                })
        unpriced_preview = judge(record(), stretch, previews=1)
        self.assertEqual(unpriced_preview["verdict"], "not provable")
        self.assertIn(f"{tm.PREVIEW}: charge is unset", unpriced_preview["reasons"])
        missing_preview = judge(record(), record(), charges, previews=1)
        self.assertIn(f"{tm.PREVIEW}: stretch needs at least 1 row", missing_preview["reasons"])

    def test_fraction_charges_and_lexical_wait_boundary(self):
        stretch = record(*repetitions("key_prose", 1.2), *repetitions("wait", 1))
        typing = b'{"n":1,"class":"key_prose","units":299999}\n'
        for seconds, verdict in ((b"1.2", "within 100 hours"), (b"1.200000000000000000001", "above")):
            run = seal(typing + b'{"n":2,"class":"wait","units":1,"seconds":' + seconds + b"}\n", 2)
            self.assertEqual(judge(run, stretch)["verdict"], verdict)
        run = record(row("read_prose", 35), newline=b"\r\n")
        stretch = record(*[row("read_prose", 35, seconds=12) for _ in range(5)], newline=b"\r\n")
        self.assertEqual(judge(run, stretch)["hours_by_class"]["read_prose"], Fraction(12, 3600))
        slow = b'{"n":1,"class":"key_prose","units":1,"seconds":1.200000000000000000001}\n'
        stretch = seal(slow + b"".join(
            dump({"n": n, **row("key_prose", seconds=1)}) + b"\n" for n in range(2, 6)
        ), 5)
        self.assertEqual(judge(record(row("key_prose")), stretch)["verdict"], "not provable")

    def test_measured_waits_need_no_evidence_from_the_stretch(self):
        report = judge(record(row("point"), row("wait", seconds=7200)), record(*repetitions("point", 1)))
        self.assertEqual((report["verdict"], report["reasons"]), ("within 100 hours", []))
        self.assertEqual(report["hours_by_class"]["wait"], 2)

    def test_record_footer_sequences_counts_and_closed_types(self):
        a = dump({"n": 1, **row("point")}) + b"\n"
        b = dump({"n": 2, **row("point")}) + b"\n"
        trials = [
            (b"", "missing footer"),
            (a, "wrong fields"),
            (seal(a + b, 1), "wrong row count"),
            (seal(a, True), "wrong row count"),
            (seal(a + a, 2), "wrong sequence number"),
            (seal(b + a, 2), "wrong sequence number"),
            (seal(b, 1), "wrong sequence number"),
            (seal(a + b, 2).replace(b'"n":2', b'"n":3'), "footer digest mismatch"),
            (record(row("point", n=True)), "wrong sequence number"),
            (record(row("point", True)), "positive integer units"),
            (record(row("point", 1.0)), "positive integer units"),
            (record(row("point", 0)), "positive integer units"),
            (record(row("wait")), "wrong fields"),
            (record(row("wait", seconds=True)), "nonnegative seconds"),
            (record(row("wait", seconds=-1)), "nonnegative seconds"),
            (record(row("wait", seconds="1")), "nonnegative seconds"),
            (seal(b'{"n":1,"class":"wait","units":1,"seconds":NaN}\n', 1), "invalid JSON"),
            (seal(b'{"n":1,"class":"wait","units":1,"seconds":1e99999999}\n', 1), "invalid JSON"),
            (seal(b'{"n":1,"class":"point","units":1,"units":1}\n', 1), "invalid JSON"),
            (seal(b'\xff\n', 1), "invalid JSON"),
        ]
        for malformed, error in trials:
            with self.subTest(malformed=malformed), self.assertRaisesRegex(ValueError, error):
                judge(malformed, record())
        for counter in ("commits", "previews", "script_starts"):
            for malformed in (True, -1, "1", []):
                with self.subTest(counter=counter, malformed=malformed), self.assertRaisesRegex(ValueError, counter):
                    judge(record(), record(), **{counter: malformed})
        with self.assertRaisesRegex(ValueError, "stretch: footer digest mismatch"):
            stretch = seal(a, 1).replace(b'"n":1', b'"n":2')
            judge(record(row("point")), stretch)

    def test_driver_digest_does_not_verify_original_classification(self):
        stretch = record(*repetitions("key_code", 1))
        actual = record(row("key_code", 300_001))
        false_original_record = record(row("key_code", 1))
        self.assertEqual(judge(actual, stretch)["verdict"], "above")
        self.assertEqual(judge(false_original_record, stretch)["verdict"], "within 100 hours")


class CliTest(unittest.TestCase):
    def setUp(self):
        self.root = ROOT / f"k2-test-{uuid4().hex}"
        self.root.mkdir()
        self.addCleanup(self.root.rmdir)
        self.run = self.root / "run.jsonl"
        self.stretch = self.root / "stretch.jsonl"
        self.charges = self.root / "table.json"
        self.output = self.root / "report.json"
        for path in (self.run, self.stretch, self.charges, self.output):
            self.addCleanup(path.unlink, missing_ok=True)
        self.run.write_bytes(record(row("point")))
        self.stretch.write_bytes(record(*repetitions("point", 1)))
        self.charges.write_bytes(TABLE)

    def argv(self, output=None):
        return [
            str(self.run), str(self.stretch), "--charges", str(self.charges),
            "--run-sha256", digest(self.run.read_bytes()), "--charges-sha256", digest(TABLE),
            "--commits", "0", "--previews", "0", "--script-starts", "0",
            "-o", str(self.output if output is None else output),
        ]

    def invoke(self, output=None):
        with redirect_stdout(StringIO()) as stdout, redirect_stderr(StringIO()) as stderr:
            code = tm.main(self.argv(output))
        return code, stdout.getvalue(), stderr.getvalue()

    def test_j24_exclusive_report_creation_preserves_existing_files(self):
        code, _, stderr = self.invoke()
        self.assertEqual(code, 0, stderr)
        report = json.loads(self.output.read_bytes())
        self.assertEqual(report["hours_by_class"], {"point": "1/2400"})
        paths = (self.run, self.stretch, self.charges, self.output)
        original = [digest(path.read_bytes()) for path in paths]
        subdirectory = self.root / "subdir"
        subdirectory.mkdir()
        self.addCleanup(subdirectory.rmdir)
        for path in (*paths, subdirectory / ".." / self.run.name):
            with self.subTest(path=path.name):
                code, _, stderr = self.invoke(path)
                self.assertEqual(code, 2)
                self.assertIn("output already exists", stderr)
                self.assertEqual([digest(path.read_bytes()) for path in paths], original)

    def test_j25_containers_and_private_fields_exit_cleanly(self):
        private = "sensitive-input-string"
        trials = [row([private]), row({"name": private}), row("wait", seconds=[private])]
        for field in ("panel", "function", "orbit", "branch", "key", "path", "title", "file_name"):
            for value in ([private], {"value": private}):
                trials.append(row("point", **{field: value}))
        trials.append(row("excluded", reason={"value": private}))
        for event in trials:
            with self.subTest(event=event):
                self.run.write_bytes(record(event))
                code, stdout, stderr = self.invoke()
                self.assertEqual(code, 2)
                self.assertIn("run row 1:", stderr)
                self.assertNotIn("Traceback", stderr)
                self.assertNotIn(private, stderr + stdout)
                self.assertFalse(self.output.exists())

    def test_cli_requires_digests_and_writes_not_provable_to_a_new_path(self):
        for flag in ("--run-sha256", "--charges-sha256"):
            args = self.argv()
            index = args.index(flag)
            del args[index:index + 2]
            with self.subTest(flag=flag), redirect_stderr(StringIO()), self.assertRaises(SystemExit) as err:
                tm.main(args)
            self.assertEqual(err.exception.code, 2)
        self.run.write_bytes(record(row("planning")))
        code, _, stderr = self.invoke()
        self.assertEqual(code, 1, stderr)
        self.assertEqual(json.loads(self.output.read_bytes())["verdict"], "not provable")


if __name__ == "__main__":
    unittest.main()
