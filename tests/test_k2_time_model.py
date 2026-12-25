"""K2 time counts, evidence integrity, and the CLI's private-input boundary."""

from contextlib import redirect_stderr, redirect_stdout
from fractions import Fraction
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from test_k2_share import EFFECT, HAND, JOURNAL, SCRIPT, commit, digest, dump, replay, step
import time_model as tm


def event(kind, **fields):
    return dict(kind=kind, **fields)


def numbered(rows):
    return [dict(row, n=n) for n, row in enumerate(rows, 1)]


def charges(**rates):
    return dump(dict.fromkeys(tm.CLASSES, 1) | rates)


def stretch(**by_class):
    rows = [event(kind, units=1, seconds=s) for kind, times in by_class.items() for s in times]
    return dump(dict(version=1, rows=numbered(rows)))


def host(*rows):
    return dump(dict(version=1, journal_sha256=JOURNAL, events=numbered(rows)))


REPLAY = dump(replay(commit(HAND, step(1))))
KEY = event("key")
OWNER = dict(solve_plan=[1], orbit_plan=[1], decision=[1], key=[1] * 5)


def judge(events, samples=None, table=None, played=REPLAY, **kwargs):
    samples = stretch(**OWNER) if samples is None else samples
    table = charges() if table is None else table
    pins = dict(host_sha256=digest(events), replay_sha256=digest(played),
                approved_sha256=tm.approval_digest(table, samples))
    return tm.judge(events, played, samples, table, **(pins | kwargs))


class TimeTests(unittest.TestCase):
    def test_j28_equal_length_replacement_and_revert_charge_every_character(self):
        edit = event("edit", inserted=2, removed=2)
        samples = stretch(**OWNER, edit=[1] * 5)
        table = charges(edit=60_000)
        original = host(KEY, edit, edit)
        self.assertEqual(judge(original, samples, table)["verdict"], "above")
        result = judge(host(KEY, edit), samples, table)
        self.assertEqual(result["verdict"], "within 100 hours")
        self.assertEqual(result["host_counts"]["edit"], 4)
        self.assertEqual(result["hours_by_class"]["edit"], Fraction(200, 3))
        with self.assertRaisesRegex(ValueError, "host: SHA-256"):
            judge(host(KEY, edit), samples, table, host_sha256=digest(original))

    def test_j29_sum_overlapping_jobs_and_charge_all_thinking(self):
        a, b = event("job_start", id=1, ns=0), event("job_start", id=2, ns=10**9)
        starts = (event("script_start", id=1, source_sha256=EFFECT),
                  event("script_start", id=2, source_sha256=EFFECT))
        end_a, end_b = event("job_end", id=1, ns=2 * 10**9), event("job_end", id=2, ns=4 * 10**9)
        previews = (event("preview", id=1), event("preview", id=2))
        countable = host(KEY, a, starts[0], KEY, b, starts[1], end_a, *previews, end_b, KEY)
        played = dump(replay(commit(SCRIPT, step(8, [(0, "cycle")], [(0, 0, False)]),
                                    undone=True, discarded=True)))
        samples = stretch(**OWNER, script_check=[1], script_design=[1], diagnosis=[1], preview=[1] * 5)
        report = judge(countable, samples, played=played)
        self.assertEqual(report["host_counts"], {"key": 3, "solve_plan": 1, "orbit_plan": 35,
                                                 "decision": 1, "diagnosis": 1, "preview": 2,
                                                 "script_check": 2, "script_design": 1})
        self.assertEqual(report["hours_by_class"]["wait"], Fraction(5, 3600))
        self.assertEqual(report["total_hours"], Fraction(51, 3600))
        self.assertEqual(judge(countable, samples, charges(solve_plan=None), played)["verdict"], "not provable")
        with self.assertRaisesRegex(ValueError, "job start has no end"):
            judge(host(KEY, a))
        with self.assertRaisesRegex(ValueError, "job end has no start"):
            judge(host(KEY, end_a))

    def test_j30_approval_binds_exact_stretch_and_table_bytes(self):
        long = stretch(**(OWNER | {"key": [1] * 5 + [2]}))
        short = stretch(**OWNER)
        approved = tm.approval_digest(charges(), long)
        self.assertEqual(judge(host(KEY), long, approved_sha256=approved)["verdict"], "not provable")
        with self.assertRaisesRegex(ValueError, "owner approval"):
            judge(host(KEY), short, approved_sha256=approved)
        with self.assertRaisesRegex(ValueError, "owner approval"):
            judge(host(KEY), long, charges(key=2), approved_sha256=approved)

    def test_j31_only_used_classes_need_coverage_and_fit(self):
        unused_slow = stretch(**OWNER, button=[99])
        self.assertEqual(judge(host(KEY), unused_slow)["verdict"], "within 100 hours")
        samples = stretch(**(OWNER | {"key": [1] * 4, "orbit_plan": []}))
        self.assertEqual(judge(host(KEY), samples)["reasons"],
                         ["key: insufficient stretch rows", "orbit_plan: insufficient stretch rows"])
        self.assertEqual(judge(host(KEY), stretch(**(OWNER | {"key": [1] * 4 + [2]})))["reasons"],
                         ["key: a stretch row exceeded its charge"])
        self.assertEqual(judge(host(KEY), table=Path(tm.CHARGES_PATH).read_bytes())["verdict"], "not provable")

    def test_all_input_classes_and_exact_hour_boundary(self):
        keys = ["button", "drag", "scroll"]
        report = judge(host(KEY, *(event(k) for k in keys)), stretch(**OWNER, **dict.fromkeys(keys, [1] * 5)))
        self.assertEqual(report["total_hours"], Fraction(41, 3600))
        self.assertEqual(judge(host(KEY), table=charges(solve_plan=359_963))["total_hours"], 100)
        self.assertEqual(judge(host(KEY), table=charges(solve_plan=359_963))["verdict"], "within 100 hours")
        self.assertEqual(judge(host(KEY), table=charges(solve_plan=359_964))["verdict"], "above")

    def test_bad_records_raise_and_do_not_repeat_private_data(self):
        original = json.loads(host(KEY))
        invalid = [host(), host(event("private payload")), host(dict(KEY, text="private payload")),
                   host(KEY, event("edit", removed=-1, inserted=1)),
                   host(KEY, event("preview", id=1), event("preview", id=1)),
                   host(KEY, event("script_start", id=1, source_sha256=EFFECT)),
                   host(KEY, event("job_start", id=1, ns=9), event("job_end", id=1, ns=8)),
                   dump(dict(original, journal_sha256=EFFECT)),
                   dump(dict(original, events=[dict(KEY, n=2)])),
                   host(KEY).replace(b'"n":1', b'"n":1,"n":1')]
        for raw in invalid:
            with self.subTest(raw=raw), self.assertRaises(ValueError) as error:
                judge(raw)
            self.assertNotIn("private payload", str(error.exception))
        for table in (charges(key=-1), charges(key=True), charges(key="private payload"),
                      charges(extra=1), charges().replace(b'"edit":1', b'"edit":1e100000')):
            with self.assertRaises(ValueError):
                judge(host(KEY), table=table)

    def test_cli_uses_an_exclusive_output_and_rejects_private_fields(self):
        paths = dict(host=host(KEY), replay=REPLAY, stretch=stretch(**OWNER), charges=charges())
        argv = ["host", "replay", "stretch", "--charges", "charges", "--host-sha256", digest(paths["host"]),
                "--replay-sha256", digest(REPLAY), "--approved-sha256",
                tm.approval_digest(paths["charges"], paths["stretch"]), "-o", "output"]
        with patch.object(Path, "read_bytes", autospec=True, side_effect=lambda p: paths[str(p)]):
            with patch.object(Path, "open", side_effect=FileExistsError) as output, redirect_stderr(StringIO()):
                self.assertEqual(tm.main(argv), 2)
                output.assert_called_once_with("x", encoding="utf-8")
            class Report(StringIO):
                def __exit__(self, *args):
                    return False
            report = Report()
            with patch.object(Path, "open", return_value=report), redirect_stdout(StringIO()):
                self.assertEqual(tm.main(argv), 0)
            self.assertEqual(json.loads(report.getvalue())["verdict"], "within 100 hours")
            paths["host"] = host(dict(KEY, text="private payload"))
            argv[6] = digest(paths["host"])
            with patch.object(Path, "open") as output, redirect_stderr(StringIO()) as err:
                self.assertEqual(tm.main(argv), 2)
                output.assert_not_called()
                self.assertNotIn("private payload", err.getvalue())


if __name__ == "__main__":
    unittest.main()
