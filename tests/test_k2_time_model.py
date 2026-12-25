"""K2 time counts, evidence integrity, and the CLI's private-input boundary."""

from collections import Counter
from contextlib import redirect_stderr, redirect_stdout
from fractions import Fraction
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from test_k2_played import feel
from test_k2_share import EFFECT, HAND, JOURNAL, PIECES, RECIPE, SCRIPT, commit, digest, dump, replay, step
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


def host(*rows, written=None):
    """A host file. An `input` can name the `tag` of a row; it is null if that row is left out.

    The counts agree with the rows, but for the kinds that `written` names.
    """
    tags = {row["tag"]: n for n, row in enumerate(rows, 1) if "tag" in row}
    events = [{key: tags.get(value) if key == "input" and type(value) is str else value
               for key, value in row.items() if key != "tag"} for row in rows]
    counts = Counter(row["kind"] for row in rows)
    return dump(dict(version=2, journal_sha256=JOURNAL, events=numbered(events),
                     written={kind: counts[kind] for kind in tm.EVENTS} | (written or {})))


def script(ident, start, end, tag=None, source=EFFECT):
    """The rows of one script job, from its start to its end."""
    return (event("job_start", id=ident, ns=start), event("script_start", id=ident, input=tag, source_sha256=source),
            event("job_end", id=ident, ns=end))


KEY = event("key")
TWIST = (event("key", tag="t"), event("commit", commit=1, input="t", preview=None))
REPLAY = dump(replay(commit(HAND, step(1))))
OWNER = dict(solve_plan=[1], orbit_plan=[1], decision=[1], key=[1] * 5)

# A whole small solve: a script with an error, its correction, two prepared commits and one direct twist.
SECOND = 10**9
ES = [event("edit", inserted=40, removed=0), event("button", tag="run 1"), *script(1, 0, SECOND, "run 1", JOURNAL),
      event("edit", inserted=3, removed=2), event("button", tag="run 2"), *script(2, 2 * SECOND, 4 * SECOND, "run 2"),
      event("preview", id=1, script=2, recipe_sha256=RECIPE), event("button", tag="apply 1"),
      event("commit", commit=1, input="apply 1", preview=1),
      event("key", tag="twist"), event("commit", commit=2, input="twist", preview=None),
      event("button", tag="run 3"), *script(3, 5 * SECOND, 7 * SECOND, "run 3"),
      event("preview", id=2, script=3, recipe_sha256=EFFECT), event("button", tag="apply 2"),
      event("commit", commit=3, input="apply 2", preview=2)]
FACTORS = [step(8, [(33, "cycle")], [(piece, 33, False)]) for piece in PIECES[33][:19]]
ES_COMMITS = (commit(SCRIPT, *FACTORS[:10]), commit(HAND, step(1)), commit(SCRIPT, *FACTORS[10:], recipe=EFFECT))
ES_REPLAY = dump(replay(*ES_COMMITS))
ES_STRETCH = stretch(**OWNER, button=[1] * 5, edit=[1] * 5, preview=[1] * 5, script_check=[1], script_design=[1])


def judge(events, samples=None, table=None, played=REPLAY, *, ranges=None, **kwargs):
    samples = stretch(**OWNER) if samples is None else samples
    table = charges() if table is None else table
    pins = dict(host_sha256=digest(events), replay_sha256=digest(played),
                approved_sha256=tm.approval_digest(table, samples))
    return tm.judge(events, played, samples, table, **(pins | kwargs), ranges=ranges)


def judge_es(rows=ES, table=None, played=ES_REPLAY, written=None, **kwargs):
    return judge(host(*rows, written=written), ES_STRETCH, table, played, **kwargs)


def at(tag):
    """The place of a tagged row, or of the first row that has all the fields of a dict."""
    return next(i for i, row in enumerate(ES)
                if (row.get("tag") == tag if type(tag) is str else tag.items() <= row.items()))


def changed(place, **fields):
    rows = list(ES)
    rows[at(place)] = rows[at(place)] | fields
    return rows


def left_out(*places):
    gone = [at(place) for place in places]
    return [row for i, row in enumerate(ES) if i not in gone]


class TimeTests(unittest.TestCase):
    def test_the_standard_expert_unit_holds_on_a_whole_honest_run(self):
        report = judge_es()
        self.assertEqual((report["reasons"], report["verdict"], report["all_three_hold"]), ([], "within 100 hours", True))
        self.assertEqual(report["host_counts"], {
            "key": 1, "button": 5, "edit": 45, "preview": 2, "solve_plan": 1, "orbit_plan": 35, "decision": 3,
            "script_check": 3, "script_design": 2})
        self.assertEqual(report["total_hours"], Fraction(97 + 5, 3600))
        shown = report["thresholds"]
        self.assertEqual(shown["share"], dict(needed="at least 95 percent", scripted=19, of=20,
                                              percent_cut_down="95.00", holds=True))
        self.assertEqual(shown["commits"], dict(needed="at most 900", count=3, holds=True))
        self.assertEqual(shown["hours"], dict(needed="at most 100", hours=Fraction(17, 600), hours_cut_up="0.03",
                                              holds=True))

    def test_all_three_thresholds_are_needed(self):
        worse = dump(replay(ES_COMMITS[0], commit(HAND, step(2)), ES_COMMITS[2]))
        report = judge_es(played=worse)
        self.assertEqual((report["verdict"], report["all_three_hold"]), ("within 100 hours", False))
        self.assertEqual(report["thresholds"]["share"]["percent_cut_down"], "90.47")
        many = [commit(HAND, step(1))] * 901
        twists = [row for n in range(901) for row in (event("key", tag=n), event("commit", commit=n + 1, input=2 * n + 1,
                                                                                 preview=None))]
        report = judge(host(*twists), played=dump(replay(*many)))
        self.assertEqual((report["thresholds"]["commits"]["count"], report["thresholds"]["commits"]["holds"]), (901, False))
        unsolved = judge_es(played=dump(replay(*ES_COMMITS, solved=False)))
        self.assertEqual((unsolved["verdict"], unsolved["reasons"][0]), ("not provable", "exact solve missing"))
        self.assertFalse(any(unsolved["thresholds"][key]["holds"] for key in ("share", "hours")))

    def test_a_thinking_charge_has_no_default_and_the_asked_range_decides_nothing(self):
        for kind in ("solve_plan", "orbit_plan", "decision", "script_check", "script_design"):
            report = judge_es(table=charges(**{kind: None}))
            self.assertEqual((report["reasons"], report["total_hours"]), ([f"{kind}: charge is unset"], None))
        asked = tm.asked_range(["decision=60:120.5", "orbit_plan=3600:36000"])
        report = judge_es(table=charges(decision=None), ranges=asked)
        self.assertEqual((report["verdict"], report["all_three_hold"]), ("not provable", False))
        low, high = report["asked_range"]["low"], report["asked_range"]["high"]
        others = 97 + 5 - 3 - 35
        self.assertEqual(low["total_hours"], Fraction(others + 3 * 60 + 35 * 3600, 3600))
        self.assertEqual(high["total_hours"], Fraction(others + 35 * 36000, 3600) + Fraction("361.5") / 3600)
        self.assertEqual((low["within_the_limit"], high["within_the_limit"]), (True, False))
        self.assertEqual((low["hours_cut_up"], high["hours_cut_up"]), ("35.07", "350.12"))
        self.assertEqual(judge_es(ranges=asked)["total_hours"], judge_es()["total_hours"])
        self.assertIsNone(judge_es(table=charges(solve_plan=None), ranges=asked)["asked_range"]["low"]["total_hours"])
        for bad in (["decision"], ["decision=1"], ["decision=2:1"], ["decision=0:1"], ["key=1:2"], ["decision=1:x"],
                    ["decision=1:2", "decision=1:2"], ["decision=1:2:3"], ["decision=1/0:2"]):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                tm.asked_range(bad)

    def test_k2_02_a_missing_link_is_not_provable(self):
        lost = {
            "a script's start is missing": left_out({"kind": "script_start", "id": 3}),
            "a whole run and its input are missing": left_out("run 3", {"kind": "job_start", "id": 3},
                                                              {"kind": "script_start", "id": 3}, {"kind": "job_end", "id": 3}),
            "the input of a start is missing": left_out("run 2"),
            "the input of a commit is missing": left_out("apply 2"),
            "the preview of a commit is missing": left_out({"kind": "preview", "id": 2}),
            "a commit names no preview": changed({"kind": "commit", "commit": 3}, preview=None),
            "the last commit is missing": left_out({"kind": "commit", "commit": 3}),
        }
        for name, rows in lost.items():
            with self.subTest(name):
                report = judge_es(rows)
                self.assertEqual((report["verdict"], report["all_three_hold"]), ("not provable", False))
                self.assertTrue(any("missing" in reason or "the journal has" in reason for reason in report["reasons"]))
        for kind in tm.EVENTS:
            with self.subTest(kind=kind):
                report = judge_es(written={kind: 99})
                self.assertEqual(report["verdict"], "not provable")
                self.assertIn(f"{kind}: the host wrote 99 events", report["reasons"][0])

    def test_k2_02_a_doubled_reordered_or_contradictory_link_is_refused(self):
        def moved(place, before):
            rows = left_out(place)
            rows.insert(rows.index(ES[at(before)]), ES[at(place)])
            return rows
        wrong = {
            "one input for two actions": [row | {"input": "run 2"} if row.get("input") == "run 3" else row for row in ES],
            "a link names no earlier input": changed({"kind": "commit", "commit": 2}, input=1),
            "names no earlier input": changed({"kind": "commit", "commit": 2}, input=99),
            "input is not older than its job": moved("run 3", {"kind": "script_start", "id": 3}),
            "a preview is older than the start": moved({"kind": "preview", "id": 2}, "run 3"),
            "input is older than its preview": moved("apply 2", {"kind": "preview", "id": 2}),
            "different recipes": changed({"kind": "preview", "id": 2}, recipe_sha256=RECIPE),
            "one preview for two commits": changed({"kind": "commit", "commit": 3}, preview=1),
            "a preview of no script": changed({"kind": "preview", "id": 2}, script=None),
            "duplicate preview": changed({"kind": "preview", "id": 2}, id=1),
            "commit sequence gap": changed({"kind": "commit", "commit": 3}, commit=4),
            "a commit that the replay does not have": [*ES, event("key", tag="more"),
                                                       event("commit", commit=4, input="more", preview=None)],
            "duplicate job event": [*ES, *script(3, 8 * SECOND, 9 * SECOND)],
        }
        for message, rows in wrong.items():
            with self.subTest(message), self.assertRaisesRegex(ValueError, message):
                judge_es(rows)

    def test_j28_equal_length_replacement_and_revert_charge_every_character(self):
        edit = event("edit", inserted=2, removed=2)
        samples = stretch(**OWNER, edit=[1] * 5)
        table = charges(edit=60_000)
        original = host(*TWIST, edit, edit)
        self.assertEqual(judge(original, samples, table)["verdict"], "above")
        result = judge(host(*TWIST, edit), samples, table)
        self.assertEqual(result["verdict"], "within 100 hours")
        self.assertEqual(result["host_counts"]["edit"], 4)
        self.assertEqual(result["hours_by_class"]["edit"], Fraction(200, 3))
        with self.assertRaisesRegex(ValueError, "host: SHA-256"):
            judge(host(*TWIST, edit), samples, table, host_sha256=digest(original))

    def test_j29_sum_overlapping_jobs_and_charge_all_thinking(self):
        a, start_a, end_a = script(1, 0, 2 * SECOND, "a")
        b, start_b, end_b = script(2, SECOND, 4 * SECOND, "b")
        previews = (event("preview", id=i, script=i, recipe_sha256=RECIPE) for i in (1, 2))
        countable = host(event("key", tag="a"), a, start_a, event("key", tag="b"), b, start_b, end_a, *previews, end_b,
                         event("key", tag="c"), event("commit", commit=1, input="c", preview=2))
        played = dump(replay(commit(SCRIPT, step(8, [(0, "cycle")], [(PIECES[0][0], 0, False)]),
                                    undone=True, discarded=True)))
        samples = stretch(**OWNER, script_check=[1], script_design=[1], diagnosis=[1], preview=[1] * 5)
        report = judge(countable, samples, played=played)
        self.assertEqual(report["host_counts"], {"key": 3, "solve_plan": 1, "orbit_plan": 35,
                                                 "decision": 1, "diagnosis": 1, "preview": 2,
                                                 "script_check": 2, "script_design": 1})
        self.assertEqual(report["hours_by_class"]["wait"], Fraction(5, 3600))
        self.assertEqual(report["total_hours"], Fraction(51, 3600))
        with self.assertRaisesRegex(ValueError, "job start has no end"):
            judge(host(*TWIST, a))
        with self.assertRaisesRegex(ValueError, "job end has no start"):
            judge(host(*TWIST, end_a))

    def test_j30_approval_binds_exact_stretch_and_table_bytes(self):
        long = stretch(**(OWNER | {"key": [1] * 5 + [2]}))
        short = stretch(**OWNER)
        approved = tm.approval_digest(charges(), long)
        self.assertEqual(judge(host(*TWIST), long, approved_sha256=approved)["verdict"], "not provable")
        with self.assertRaisesRegex(ValueError, "owner approval"):
            judge(host(*TWIST), short, approved_sha256=approved)
        with self.assertRaisesRegex(ValueError, "owner approval"):
            judge(host(*TWIST), long, charges(key=2), approved_sha256=approved)

    def test_j31_only_used_classes_need_coverage_and_fit(self):
        unused_slow = stretch(**OWNER, button=[99])
        self.assertEqual(judge(host(*TWIST), unused_slow)["verdict"], "within 100 hours")
        samples = stretch(**(OWNER | {"key": [1] * 4, "orbit_plan": []}))
        self.assertEqual(judge(host(*TWIST), samples)["reasons"],
                         ["key: insufficient stretch rows", "orbit_plan: insufficient stretch rows"])
        self.assertEqual(judge(host(*TWIST), stretch(**(OWNER | {"key": [1] * 4 + [2]})))["reasons"],
                         ["key: a stretch row exceeded its charge"])
        self.assertEqual(json.loads(Path(tm.CHARGES_PATH).read_bytes()).keys(), set(tm.CLASSES))

    def test_all_input_classes_and_exact_hour_boundary(self):
        keys = ["button", "drag", "scroll"]
        report = judge(host(*TWIST, *(event(k) for k in keys)), stretch(**OWNER, **dict.fromkeys(keys, [1] * 5)))
        self.assertEqual(report["total_hours"], Fraction(41, 3600))
        report = judge(host(*TWIST), table=charges(solve_plan=359_963))
        self.assertEqual((report["total_hours"], report["verdict"]), (100, "within 100 hours"))
        report = judge(host(*TWIST), table=charges(solve_plan=359_963.001))
        self.assertEqual((report["verdict"], report["thresholds"]["hours"]["hours_cut_up"]), ("above", "100.01"))

    def test_bad_records_raise_and_do_not_repeat_private_data(self):
        original = json.loads(host(*TWIST))
        without = {key: value for key, value in original["written"].items() if key != "drag"}
        shown = event("preview", id=1, script=None, recipe_sha256=RECIPE)
        invalid = [host(*TWIST, event("private payload")), host(*TWIST, dict(KEY, text="private payload")),
                   host(*TWIST, event("edit", removed=-1, inserted=1)), host(*TWIST, event("edit", removed=0, inserted=0)),
                   host(*TWIST, shown, shown), host(*TWIST, dict(shown, script=True)),
                   host(*TWIST, dict(shown, recipe_sha256="private payload")),
                   host(*TWIST, event("script_start", id=1, input=None, source_sha256=EFFECT)),
                   host(*TWIST, *script(1, 9, 8)), host(*TWIST, *script(1, 1.5, 2)),
                   host(KEY, event("commit", commit=1, input=True, preview=None)),
                   host(KEY, event("commit", commit=True, input=1, preview=None)),
                   host(*TWIST, written={"key": -1}), host(*TWIST, written={"key": 1.0}),
                   host(*TWIST, written={"private payload": 0}), dump(dict(original, written=without)),
                   dump(dict(original, journal_sha256=EFFECT)), dump(dict(original, version=1)),
                   dump(dict(original, events=[dict(KEY, n=2)])),
                   host(*TWIST).replace(b'"n":1', b'"n":1,"n":1')]
        for raw in invalid:
            with self.subTest(raw=raw), self.assertRaises(ValueError) as error:
                judge(raw)
            self.assertNotIn("private payload", str(error.exception))
        for table in (charges(key=-1), charges(key=0), charges(key=True), charges(key="private payload"),
                      charges(extra=1), charges().replace(b'"edit":1', b'"edit":1e100000')):
            with self.assertRaises(ValueError):
                judge(host(*TWIST), table=table)

    def test_the_part_on_the_feel_completes_the_report_and_decides_nothing(self):
        whole = {"version": 1, "journal_sha256": JOURNAL, **feel()}
        for form, missing in ((whole, None), ({**whole, "journal_sha256": digest(b"")}, "feel and replay journal mismatch"),
                              ({**whole, "keep": []}, "what feels right already and must not change (feel)"),
                              ({**whole, "more": 1}, "wrong record fields")):
            report = judge_es(feel=dump(form))
            self.assertTrue(report["all_three_hold"])
            self.assertEqual((report["first_feel"]["complete"], report["first_feel"].get("missing")), (missing is None, missing))
        self.assertEqual(judge_es()["first_feel"], tm.NO_FEEL)

    def test_cli_uses_an_exclusive_output_and_rejects_private_fields(self):
        paths = dict(host=host(*ES), replay=ES_REPLAY, stretch=ES_STRETCH, charges=charges(),
                     feel=dump({"version": 1, "journal_sha256": JOURNAL, **feel()}))
        argv = ["host", "replay", "stretch", "--charges", "charges", "--host-sha256", digest(paths["host"]),
                "--replay-sha256", digest(ES_REPLAY), "--approved-sha256",
                tm.approval_digest(paths["charges"], paths["stretch"]), "--range", "decision=60:120", "-o", "output"]
        with patch.object(Path, "read_bytes", autospec=True, side_effect=lambda p: paths[str(p)]):
            with patch.object(Path, "open", side_effect=FileExistsError) as output, redirect_stderr(StringIO()):
                self.assertEqual(tm.main(argv), 2)
                output.assert_called_once_with("x", encoding="utf-8", newline="\n")
            class Report(StringIO):
                def __exit__(self, *args):
                    return False
            report, said = Report(), StringIO()
            with patch.object(Path, "open", return_value=report), redirect_stdout(said):
                self.assertEqual(tm.main([*argv, "--feel", "feel"]), 0)
            self.assertEqual(json.loads(report.getvalue())["verdict"], "within 100 hours")
            self.assertEqual(said.getvalue().splitlines(), [
                tm.LABEL, "Verdict on the time: within 100 hours",
                "share: 95.00 percent, cut down; needed: at least 95 percent; holds",
                "commits: 3; needed: at most 900; holds", "hours: 0.03, cut up; needed: at most 100; holds",
                "hours at the low end of the asked range: 0.08, cut up",
                "hours at the high end of the asked range: 0.13, cut up", "part on the feel: complete"])
            with patch.object(Path, "open", return_value=Report()), redirect_stdout(StringIO()):
                self.assertEqual(tm.main(argv), 3)
            paths["host"] = host(dict(KEY, text="private payload"))
            argv[6] = digest(paths["host"])
            with patch.object(Path, "open") as output, redirect_stderr(StringIO()) as err:
                self.assertEqual(tm.main(argv), 2)
                output.assert_not_called()
                self.assertNotIn("private payload", err.getvalue())


if __name__ == "__main__":
    unittest.main()
