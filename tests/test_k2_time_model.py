"""Tests for K2's repaired human-time model (renderer/shell/k2_reference/time_model.py).

Covers all 15 audit findings (K2-T01 to K2-T15), all cheat/mutation attempts,
the six design traces, threshold boundaries (359,999 / 360,000 / 360,001 s),
the 900-commit example (with null and example allowances), CLI, and hygiene.
Standard library only.
"""
from __future__ import annotations

import inspect
import json
import math
import re
import subprocess
import sys
import tempfile
import unittest
from fractions import Fraction
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path.insert(0, str(FOLDER))

import time_model as tm  # noqa: E402

COEFF_BYTES = (FOLDER / "time_coefficients.json").read_bytes()
SRC_CAL = "a" * 64
SRC_HOLD = "b" * 64
SRC_PLAY = "c" * 64


def enc(obj: dict) -> bytes:
    return json.dumps(tm.to_jsonable(obj), ensure_ascii=True).encode("utf-8")


def ep(eid: str, kind: str, start: int | str | Fraction, end: int | str | Fraction, **extra) -> dict:
    row = {"event_id": eid, "kind": kind, "start": start, "end": end}
    row.update(extra)
    return row


def envelope(
    fmt: str,
    episodes: list[dict],
    *,
    src: str = SRC_PLAY,
    span_start: int | str | Fraction | None = None,
    span_end: int | str | Fraction | None = None,
    event_count: int | None = None,
    lost_events: int = 0,
) -> dict:
    s0 = episodes[0]["start"] if span_start is None and episodes else (0 if span_start is None else span_start)
    s1 = max((e["end"] for e in episodes), default=s0) if span_end is None else span_end
    return {
        "format": fmt,
        "event_count": len(episodes) if event_count is None else event_count,
        "lost_events": lost_events,
        "source_digest": src,
        "span_start": s0,
        "span_end": s1,
        "episodes": episodes,
    }


def coeffs_with_allowances(**allowances: int | str | None) -> bytes:
    doc = json.loads(COEFF_BYTES.decode("utf-8"))
    for k, v in allowances.items():
        doc["thinking"][k]["allowance_seconds"] = None if v is None else str(v)
    return json.dumps(doc, ensure_ascii=True).encode("utf-8")


def make_stretch_fixture(*, with_observed_debugging: bool = False) -> tuple[bytes, bytes]:
    """Build valid calibration (t=[0, t1]) and later holdout (t=[t2, t3]) covering all 9 simple classes."""
    cal_eps: list[dict] = []
    idx = 0
    t = Fraction(0)

    def add(kind: str, dur: Fraction, **extra) -> None:
        nonlocal idx, t
        cal_eps.append(ep(f"e{idx}", kind, t, t + dur, **extra))
        idx += 1
        t += dur

    # 5 each for the 6 simple classes with published/model_choice starting ranges.
    for _ in range(5):
        add("key", Fraction(20), stratum="prose", count=100)       # 0.20 s/key in [0.08, 1.20]
    for _ in range(5):
        add("key", Fraction(75), stratum="code", count=100)        # 0.75 s/key in [0.08, 1.20]
    for _ in range(5):
        add("point", Fraction(11), count=10)                       # 1.10 s/point in [0.80, 1.50]
    for _ in range(5):
        add("device_change", Fraction(4), count=10)                # 0.40 s/change
    for _ in range(5):
        add("routine_prep", Fraction(15), count=10)                # 1.50 s/prep in [1.20, 2.00]
    for _ in range(5):
        add("read_prose", Fraction(60), count=240, panel="preview")  # 240 wpm in [175, 300]

    # 19 each for simple classes without published range (press, drag, scroll).
    for i in range(19):
        dur = Fraction(2) if i % 2 == 0 else Fraction(3)           # [0.20, 0.30] s/press for count=10
        add("press", dur, count=10)
    for i in range(19):
        dur = Fraction(1) if i % 2 == 0 else Fraction(2)           # [1, 2] s/drag
        add("drag", dur, count=1)
    for i in range(19):
        dur = Fraction(1) if i % 2 == 0 else Fraction(2)           # [1, 2] s/scroll
        add("scroll", dur, count=1)

    if with_observed_debugging:
        # 19 separate debugging episodes (separated by a simple point so they are not joined).
        for i in range(19):
            add("complex", Fraction(60 + (i % 4) * 10), class_name="debugging")  # [60, 90] s
            add("point", Fraction(1), count=1)

    cal_end = t
    hold_eps: list[dict] = []
    ht = cal_end + Fraction(100)
    h_start = ht

    def hadd(kind: str, dur: Fraction, **extra) -> None:
        nonlocal idx, ht
        hold_eps.append(ep(f"e{idx}", kind, ht, ht + dur, **extra))
        idx += 1
        ht += dur

    hadd("key", Fraction(4), stratum="prose", count=20)
    hadd("key", Fraction(15), stratum="code", count=20)
    hadd("point", Fraction(6), count=5)
    hadd("device_change", Fraction(2), count=5)
    hadd("routine_prep", Fraction(8), count=5)
    hadd("read_prose", Fraction(60), count=220, panel="preview")
    hadd("press", Fraction(1), count=4)                            # 0.25 in [0.20, 0.30]
    hadd("drag", Fraction(3, 2), count=1)                          # 1.5 in [1, 2]
    hadd("scroll", Fraction(3, 2), count=1)                        # 1.5 in [1, 2]
    if with_observed_debugging:
        hadd("complex", Fraction(75), class_name="debugging")      # 75 in [60, 90]

    return (
        enc(envelope(tm.FORMAT_STRETCH, cal_eps, src=SRC_CAL, span_start=0, span_end=cal_end)),
        enc(envelope(tm.FORMAT_STRETCH, hold_eps, src=SRC_HOLD, span_start=h_start, span_end=ht)),
    )


def run_bytes(episodes: list[dict], **kw) -> bytes:
    return enc(envelope(tm.FORMAT_RUN, episodes, src=SRC_PLAY, **kw))


class FindingsRegressionTests(unittest.TestCase):
    """One dedicated regression test for each of the 15 findings (K2-T01 to K2-T15)."""

    def test_t01_edited_model_rejected_after_holdout(self):
        cal, hold = make_stretch_fixture()
        played = run_bytes([ep("e0", "key", 0, 10, stratum="code", count=100)])
        ok = tm.judge(cal, hold, played, COEFF_BYTES)
        self.assertEqual(ok["verdict"], tm.VERDICT_WITHIN)
        # Mutate a published range (narrow key_code upper from 1.20 to 0.50).
        doc = json.loads(COEFF_BYTES.decode("utf-8"))
        doc["simple"]["key_code"]["range"] = ["0.08", "0.50"]
        with self.assertRaisesRegex(ValueError, "pin mismatch"):
            tm.judge(cal, hold, played, json.dumps(doc).encode("utf-8"))
        # Supplying a fake model_digest field is also refused.
        doc2 = json.loads(COEFF_BYTES.decode("utf-8"))
        doc2["model_digest"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "unknown"):
            tm.judge(cal, hold, played, json.dumps(doc2).encode("utf-8"))

    def test_t02_calibration_cannot_be_asserted_without_observations(self):
        cal, hold = make_stretch_fixture()
        # Asserted calibrated/supported flags are refused in coefficients.
        doc = json.loads(COEFF_BYTES.decode("utf-8"))
        doc["calibrated"] = True
        with self.assertRaisesRegex(ValueError, "unknown"):
            tm.judge(cal, hold, None, json.dumps(doc).encode("utf-8"))
        # Only 4 observations of point (< 5 required) leaves point unsupported -> not provable.
        cal_doc = json.loads(cal.decode("utf-8"))
        point_seen = 0
        kept = []
        for row in cal_doc["episodes"]:
            if row["kind"] == "point":
                point_seen += 1
                if point_seen == 5:
                    continue
            kept.append(row)
        cal_doc["episodes"] = kept
        cal_doc["event_count"] = len(kept)
        played = run_bytes([ep("e0", "point", 0, 2, count=2)])
        res = tm.judge(json.dumps(cal_doc).encode("utf-8"), hold, played, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertIn("point", res["estimate"]["unsupported_classes"])

    def test_t03_summary_only_holdout_refused(self):
        cal, _ = make_stretch_fixture()
        played = run_bytes([ep("e0", "point", 0, 2, count=2)])
        summary_hold = json.dumps({"passed": True, "model_digest": "0" * 64}).encode("utf-8")
        with self.assertRaises(ValueError):
            tm.judge(cal, summary_hold, played, COEFF_BYTES)

    def test_t04_replayed_wait_only_and_incomplete_holdout_fail(self):
        cal, hold = make_stretch_fixture()
        played = run_bytes([ep("e0", "point", 0, 2, count=2), ep("e1", "press", 2, 3, count=2)])
        # (a) Replaying calibration as holdout fails on clock and shared IDs.
        rep = tm.judge(cal, cal, played, COEFF_BYTES)
        self.assertEqual(rep["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("clock" in r or "share event_id" in r for r in rep["reasons"]))
        # (b) Wait-only holdout fails ("no charged work").
        cal_end = Fraction(json.loads(cal.decode("utf-8"))["span_end"])
        wait_hold = enc(envelope(tm.FORMAT_STRETCH, [ep("e999", "wait", cal_end + 10, cal_end + 20)], src=SRC_HOLD))
        rep2 = tm.judge(cal, wait_hold, played, COEFF_BYTES)
        self.assertEqual(rep2["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("no charged work" in r for r in rep2["reasons"]))
        # (c) Holdout missing a calibrated class used in played ('press') fails.
        hdoc = json.loads(hold.decode("utf-8"))
        hdoc["episodes"] = [e for e in hdoc["episodes"] if e["kind"] != "press"]
        hdoc["event_count"] = len(hdoc["episodes"])
        rep3 = tm.judge(cal, json.dumps(hdoc).encode("utf-8"), played, COEFF_BYTES)
        self.assertEqual(rep3["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("missing calibrated class 'press'" in r for r in rep3["reasons"]))

    def test_t05_two_thinking_observations_cannot_bound_reasoning(self):
        cal, hold = make_stretch_fixture()
        # Add 2 (and even 18) separate debugging observations with allowance=null -> still unbounded.
        cdoc = json.loads(cal.decode("utf-8"))
        t = Fraction(cdoc["span_end"])
        idx = 5000
        for _ in range(2):
            cdoc["episodes"].append(ep(f"e{idx}", "complex", t, t + 60, class_name="debugging"))
            idx += 1
            t += 60
            cdoc["episodes"].append(ep(f"e{idx}", "point", t, t + 1, count=1))
            idx += 1
            t += 1
        cdoc["span_end"] = f"{t.numerator}/{t.denominator}"
        cdoc["event_count"] = len(cdoc["episodes"])
        hdoc = json.loads(hold.decode("utf-8"))
        hs = t + 100
        # Shift holdout after extended calibration and add one debugging episode.
        old_hs = Fraction(hdoc["span_start"])
        shift = hs - old_hs
        for row in hdoc["episodes"]:
            row["start"] = f"{(Fraction(row['start']) + shift).numerator}/{(Fraction(row['start']) + shift).denominator}"
            row["end"] = f"{(Fraction(row['end']) + shift).numerator}/{(Fraction(row['end']) + shift).denominator}"
        he = Fraction(hdoc["span_end"]) + shift
        hdoc["episodes"].append(ep("e8888", "complex", he, he + 70, class_name="debugging"))
        hdoc["span_start"] = f"{hs.numerator}/{hs.denominator}"
        hdoc["span_end"] = f"{(he + 70).numerator}/{(he + 70).denominator}"
        hdoc["event_count"] = len(hdoc["episodes"])
        played = run_bytes([ep("e0", "complex", 0, 50, class_name="debugging")])
        res = tm.judge(enc(cdoc), enc(hdoc), played, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(math.isinf(res["estimate"]["upper"]))
        self.assertEqual(res["calibration"]["debugging"]["upper_mode"], "none")
        # With 19 separate observations, observed mode succeeds and states the exact 95% claim.
        cal19, hold19 = make_stretch_fixture(with_observed_debugging=True)
        res19 = tm.judge(cal19, hold19, played, COEFF_BYTES)
        self.assertEqual(res19["verdict"], tm.VERDICT_WITHIN)
        self.assertEqual(res19["calibration"]["debugging"]["upper_mode"], "observed")
        self.assertEqual(res19["observed_thinking_claim"], tm.OBSERVED_CLAIM)

    def test_t06_lost_events_wrong_count_and_duplicate_ids_fail(self):
        cal, hold = make_stretch_fixture()
        base_played = envelope(tm.FORMAT_RUN, [ep("e0", "point", 0, 2, count=2), ep("e1", "point", 2, 4, count=2)], src=SRC_PLAY)
        # Lost event in played envelope -> not provable.
        lost = dict(base_played, lost_events=1)
        res = tm.judge(cal, hold, enc(lost), COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("lost event" in r for r in res["reasons"]))
        # Wrong event_count in envelope -> not provable.
        wrong_n = dict(base_played, event_count=3)
        res2 = tm.judge(cal, hold, enc(wrong_n), COEFF_BYTES)
        self.assertEqual(res2["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("event_count mismatch" in r for r in res2["reasons"]))
        # Duplicate event_id in played -> not provable.
        dup = envelope(tm.FORMAT_RUN, [ep("e0", "point", 0, 2, count=2), ep("e0", "point", 2, 4, count=2)], src=SRC_PLAY)
        res3 = tm.judge(cal, hold, enc(dup), COEFF_BYTES)
        self.assertEqual(res3["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("duplicate event_id" in r for r in res3["reasons"]))

    def test_t07_exclusion_vocabulary_and_wait_work_protection(self):
        cal, hold = make_stretch_fixture()
        # Unknown reason refused.
        bad = run_bytes([ep("e0", "excluded", 0, 10, reason="coffee_break")])
        with self.assertRaisesRegex(ValueError, "unknown excluded reason"):
            tm.judge(cal, hold, bad, COEFF_BYTES)
        # Allowed excluded overlapping a wait NEVER removes the wait; wait under work comes off L only.
        played = run_bytes([
            ep("e0", "wait", 0, 20),
            ep("e1", "point", 4, 9, count=10),          # [8, 15] s; overlaps wait for 5 s -> L_wait=15, U_wait=20
            ep("e2", "excluded", 12, 16, reason="model_latency"),  # overlaps wait -> removes 0 s!
        ], span_start=0, span_end=20)
        res = tm.judge(cal, hold, played, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_WITHIN)
        self.assertEqual(res["estimate"]["waits"]["wait_charged_lower_seconds"], Fraction(15))
        self.assertEqual(res["estimate"]["waits"]["wait_charged_upper_seconds"], Fraction(20))
        self.assertEqual(res["estimate"]["lower"], Fraction(23))   # 8 + 15
        self.assertEqual(res["estimate"]["upper"], Fraction(35))   # 15 + 20
        # Excluded span inside holdout makes verdict not provable.
        hdoc = json.loads(hold.decode("utf-8"))
        he = Fraction(hdoc["span_end"])
        hdoc["episodes"].append(ep("e9999", "excluded", he, he + 5, reason="driver_pause"))
        hdoc["span_end"] = f"{(he + 5).numerator}/{(he + 5).denominator}"
        hdoc["event_count"] = len(hdoc["episodes"])
        res_ex = tm.judge(cal, enc(hdoc), played, COEFF_BYTES)
        self.assertEqual(res_ex["verdict"], tm.VERDICT_NOT_PROVABLE)

    def test_t08_measured_seconds_refused_and_ends_required(self):
        cal, hold = make_stretch_fixture()
        # measured_seconds is refused (even when end is present or omitted).
        with self.assertRaisesRegex(ValueError, "unknown"):
            tm.judge(cal, hold, run_bytes([{"event_id": "e0", "kind": "point", "start": 0, "end": 2, "count": 2, "measured_seconds": 2}]), COEFF_BYTES)
        # Missing end is refused.
        no_end = enc(envelope(tm.FORMAT_RUN, [{"event_id": "e0", "kind": "point", "start": 0, "count": 2}], span_start=0, span_end=2))
        with self.assertRaisesRegex(ValueError, "missing"):
            tm.judge(cal, hold, no_end, COEFF_BYTES)
        # Overlapping work with explicit ends gives not provable.
        ov = run_bytes([ep("e0", "point", 0, 10, count=2), ep("e1", "point", 5, 12, count=2)])
        res = tm.judge(cal, hold, ov, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("overlapping charged work" in r for r in res["reasons"]))

    def test_t09_complex_count_above_one_refused(self):
        cal, hold = make_stretch_fixture(with_observed_debugging=True)
        bad_played = run_bytes([ep("e0", "complex", 0, 120, class_name="debugging", count=2)])
        with self.assertRaisesRegex(ValueError, "count must be 1"):
            tm.judge(cal, hold, bad_played, COEFF_BYTES)
        # Also refused in holdout.
        hdoc = json.loads(hold.decode("utf-8"))
        for row in hdoc["episodes"]:
            if row["kind"] == "complex":
                row["count"] = 2
        with self.assertRaisesRegex(ValueError, "count must be 1"):
            tm.judge(cal, enc(hdoc), None, COEFF_BYTES)

    def test_t10_no_threshold_or_min_rep_overrides_and_no_calibrated_base(self):
        params = list(inspect.signature(tm.judge).parameters)
        self.assertEqual(params, ["calibration", "holdout", "played", "coefficients"])
        # CLI refuses --threshold and --min-repetitions.
        cli = [sys.executable, "-B", str(FOLDER / "time_model.py")]
        p = subprocess.run([*cli, "--threshold", "999999", "a", "b"], capture_output=True, text=True, timeout=30)
        self.assertNotEqual(p.returncode, 0)
        # Old-style calibrated base table is refused.
        old_base = json.dumps({"format": "m600-k2-time-calibration/1", "calibrated": True, "coefficients": {}}).encode("utf-8")
        cal, hold = make_stretch_fixture()
        with self.assertRaises(ValueError):
            tm.judge(cal, hold, None, old_base)

    def test_t11_exact_json_decimal_parsing_near_threshold(self):
        cal, hold = make_stretch_fixture()
        # 360000.0000000000001 rounds down to 360000.0 in IEEE 754 float, but exact parsing keeps it > 360000.
        above_raw = (
            '{"format":"m600-k2-agent-run/1","event_count":1,"lost_events":0,'
            f'"source_digest":"{SRC_PLAY}","span_start":0,"span_end":360000.0000000000001,'
            '"episodes":[{"event_id":"e0","kind":"wait","start":0,"end":360000.0000000000001}]}'
        ).encode("utf-8")
        res_above = tm.judge(cal, hold, above_raw, COEFF_BYTES)
        self.assertEqual(res_above["verdict"], tm.VERDICT_ABOVE)
        self.assertGreater(res_above["estimate"]["upper"], tm.THRESHOLD_SECONDS)
        # Just below threshold passes.
        below_raw = above_raw.replace(b"360000.0000000000001", b"359999.9999999999999")
        res_below = tm.judge(cal, hold, below_raw, COEFF_BYTES)
        self.assertEqual(res_below["verdict"], tm.VERDICT_WITHIN)

    def test_t12_owner_stretch_coverage_timing_and_no_cli(self):
        text = (FOLDER / "owner_stretch.md").read_text(encoding="utf-8")
        self.assertIn("30 minutes", text.lower())
        self.assertNotIn("off the clock", text.lower())
        self.assertNotIn("python -B", text)
        for cls in tm.SIMPLE_CLASSES:
            self.assertIn(f"`{cls}`", text)
        for cls in ("planning", "original_script_design", "debugging", "new_orbit_adaptation",
                    "buffer_end_reasoning", "geometric_comparison", "complicated_preview_inspection"):
            self.assertIn(f"`{cls}`", text)
        self.assertIn("not yet wired into the shell", text)

    def test_t13_privacy_closed_tags_opaque_ids_and_unlisted(self):
        cal, hold = make_stretch_fixture()
        # Non-opaque event_id refused.
        with self.assertRaisesRegex(ValueError, "event_id"):
            tm.judge(cal, hold, run_bytes([ep("secret_id", "point", 0, 1, count=1)]), COEFF_BYTES)
        # Arbitrary panel refused.
        with self.assertRaisesRegex(ValueError, "unknown panel"):
            tm.judge(cal, hold, run_bytes([ep("e0", "point", 0, 1, count=1, panel="private_notes")]), COEFF_BYTES)
        # Raw key field refused.
        with self.assertRaisesRegex(ValueError, "unknown"):
            tm.judge(cal, hold, run_bytes([ep("e0", "key", 0, 1, stratum="prose", count=1, raw_key="secret")]), COEFF_BYTES)
        # Unlisted thinking class never leaks its raw text into the report.
        unlisted = run_bytes([ep("e0", "complex", 0, 10, class_name="secret_private_thought")])
        res = tm.judge(cal, hold, unlisted, COEFF_BYTES)
        dumped = json.dumps(tm.to_jsonable(res))
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertIn("unlisted", dumped)
        self.assertNotIn("secret_private_thought", dumped)
        self.assertNotIn("name", res["input_digests"])

    def test_t14_semantic_null_for_undefined_errors_and_provenance(self):
        cal, hold = make_stretch_fixture()
        # Add an unlisted complex episode to holdout so holdout relative errors are undefined (None -> null, NOT "infinity").
        hdoc = json.loads(hold.decode("utf-8"))
        he = Fraction(hdoc["span_end"])
        hdoc["episodes"].append(ep("e9999", "complex", he, he + 10, class_name="novel_thought"))
        hdoc["span_end"] = f"{(he + 10).numerator}/{(he + 10).denominator}"
        hdoc["event_count"] = len(hdoc["episodes"])
        res = tm.judge(cal, enc(hdoc), None, COEFF_BYTES)
        ser = tm.to_jsonable(res)
        self.assertIsNone(ser["holdout"]["relative_errors"]["upper"])
        self.assertEqual(ser["holdout"]["predicted_upper_without_allowances"], "infinity")
        # Starting range kinds and observation IDs are preserved in calibration provenance.
        self.assertEqual(res["calibration"]["point"]["range_kind"], "calibrated_hull_with_published")
        self.assertEqual(res["calibration"]["device_change"]["range_kind"], "calibrated_hull_with_published_point")
        self.assertEqual(res["calibration"]["routine_prep"]["range_kind"], "calibrated_hull_with_model_choice")
        self.assertEqual(res["calibration"]["press"]["range_kind"], "calibrated_empirical")
        self.assertEqual(len(res["calibration"]["point"]["observation_ids"]), 5)
        self.assertIn("min", res["calibration"]["point"]["extremal_ids"])

    def test_t15_consolidation_and_removed_unused_code(self):
        src = (FOLDER / "time_model.py").read_text(encoding="utf-8")
        for removed in ("scale_upper", "episodes_inc", "normalize_coefficients", "_load_holdout_file", "JSONDecodeError"):
            self.assertNotIn(removed, src)
        self.assertLess(len(src.splitlines()), 650)


class CheatAttemptsTests(unittest.TestCase):
    """All cheat/mutation attempts listed in TASK.md item 3 plus extra JSON integrity mutations."""

    def test_cheat_leave_events_out(self):
        cal, hold = make_stretch_fixture()
        # (a) Drop an event without updating event_count -> not provable.
        raw_eps = [ep("e0", "point", 0, 10, count=2), ep("e1", "wait", 10, 20)]
        dropped = envelope(tm.FORMAT_RUN, [raw_eps[0]], src=SRC_PLAY, span_start=0, span_end=20, event_count=2)
        res_a = tm.judge(cal, hold, enc(dropped), COEFF_BYTES)
        self.assertEqual(res_a["verdict"], tm.VERDICT_NOT_PROVABLE)
        # (b) Drop an event AND fake event_count -> unexplained gap [10, 20] counts in U!
        faked = envelope(tm.FORMAT_RUN, [raw_eps[0]], src=SRC_PLAY, span_start=0, span_end=20, event_count=1)
        res_b = tm.judge(cal, hold, enc(faked), COEFF_BYTES)
        self.assertEqual(res_b["estimate"]["unexplained_seconds"], Fraction(10))
        self.assertEqual(res_b["estimate"]["upper"], Fraction(13))  # 2*1.5 + 10 unexplained

    def test_cheat_lengthen_pause(self):
        cal, hold = make_stretch_fixture()
        # Lengthen model_latency so it overlaps a wait and charged work -> neither is removed.
        played = run_bytes([
            ep("e0", "excluded", 0, 100, reason="model_latency"),
            ep("e1", "wait", 10, 40),
            ep("e2", "point", 50, 60, count=10),
        ], span_start=0, span_end=100)
        res = tm.judge(cal, hold, played, COEFF_BYTES)
        self.assertEqual(res["estimate"]["waits"]["wait_charged_upper_seconds"], Fraction(30))
        self.assertEqual(res["estimate"]["by_class"]["point"]["upper"], Fraction(15))
        self.assertEqual(res["estimate"]["excluded"]["effective_seconds"], Fraction(60))
        # Lengthening an unlabeled gap in holdout makes actual span exceed predicted upper -> holdout misses.
        hdoc = json.loads(hold.decode("utf-8"))
        he = Fraction(hdoc["span_end"])
        hdoc["span_end"] = f"{(he + 500).numerator}/{(he + 500).denominator}"
        res_h = tm.judge(cal, enc(hdoc), played, COEFF_BYTES)
        self.assertEqual(res_h["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertFalse(res_h["holdout"]["passed"])

    def test_cheat_hide_thinking_in_reading(self):
        cal, hold = make_stretch_fixture()
        # (a) read_prose on code/puzzle panel is refused.
        for bad_panel in ("editor", "scriptview", "canvas", "global", "local"):
            with self.subTest(panel=bad_panel), self.assertRaisesRegex(ValueError, "non-prose panel"):
                tm.judge(cal, hold, run_bytes([ep("e0", "read_prose", 0, 60, count=100, panel=bad_panel)]), COEFF_BYTES)
        # (b) Hiding 180 s of thinking inside 30 words of read_prose in holdout misses holdout!
        hdoc = json.loads(hold.decode("utf-8"))
        he = Fraction(hdoc["span_end"])
        hdoc["episodes"].append(ep("e9991", "read_prose", he, he + 180, count=30, panel="preview"))
        hdoc["span_end"] = f"{(he + 180).numerator}/{(he + 180).denominator}"
        hdoc["event_count"] = len(hdoc["episodes"])
        res_h = tm.judge(cal, enc(hdoc), run_bytes([ep("e0", "point", 0, 2, count=2)]), COEFF_BYTES)
        self.assertEqual(res_h["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertFalse(res_h["holdout"]["passed"])
        # (c) Semantic mislabeling in played on an allowed prose panel with plausible word count:
        # document honestly that time_model.py cannot detect a semantic lie inside a prose panel on its own.
        played_lie = run_bytes([ep("e0", "read_prose", 0, 10, count=50, panel="preview")])
        res_lie = tm.judge(cal, hold, played_lie, COEFF_BYTES)
        self.assertEqual(res_lie["verdict"], tm.VERDICT_WITHIN)

    def test_cheat_count_episode_twice_and_split_thinking(self):
        cal, hold = make_stretch_fixture()
        # Same interval duplicated with a second event_id -> overlapping charged work -> not provable.
        dup_span = run_bytes([ep("e0", "point", 0, 5, count=2), ep("e1", "point", 0, 5, count=2)])
        res = tm.judge(cal, hold, dup_span, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        # Cutting one debugging episode into 19 back-to-back episodes with no other work between them
        # joins them into 1 observation (< 19) -> still unbounded -> not provable!
        cdoc = json.loads(cal.decode("utf-8"))
        t = Fraction(cdoc["span_end"])
        idx = 6000
        for _ in range(19):
            cdoc["episodes"].append(ep(f"e{idx}", "complex", t, t + 5, class_name="debugging"))
            idx += 1
            t += 5
        cdoc["span_end"] = f"{t.numerator}/{t.denominator}"
        cdoc["event_count"] = len(cdoc["episodes"])
        hdoc = json.loads(hold.decode("utf-8"))
        shift = (t + 100) - Fraction(hdoc["span_start"])
        for row in hdoc["episodes"]:
            row["start"] = f"{(Fraction(row['start']) + shift).numerator}/{(Fraction(row['start']) + shift).denominator}"
            row["end"] = f"{(Fraction(row['end']) + shift).numerator}/{(Fraction(row['end']) + shift).denominator}"
        hdoc["span_start"] = f"{(Fraction(hdoc['span_start']) + shift).numerator}/{(Fraction(hdoc['span_start']) + shift).denominator}"
        hdoc["span_end"] = f"{(Fraction(hdoc['span_end']) + shift).numerator}/{(Fraction(hdoc['span_end']) + shift).denominator}"
        res_split = tm.judge(enc(cdoc), enc(hdoc), run_bytes([ep("e0", "complex", 0, 10, class_name="debugging")]), COEFF_BYTES)
        self.assertEqual(res_split["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertEqual(res_split["calibration"]["debugging"]["samples"], 1)

    def test_cheat_swap_calibration_and_holdout_or_formats(self):
        cal, hold = make_stretch_fixture()
        played = run_bytes([ep("e0", "point", 0, 2, count=2)])
        # Swapping calibration and holdout fails clock order (and calibration lacks 5/19 samples).
        res = tm.judge(hold, cal, played, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(any("clock" in r for r in res["reasons"]))
        # Passing played run as calibration or calibration as played is refused by format check.
        with self.assertRaisesRegex(ValueError, "expected format"):
            tm.judge(played, hold, played, COEFF_BYTES)
        with self.assertRaisesRegex(ValueError, "expected format"):
            tm.judge(cal, hold, cal, COEFF_BYTES)

    def test_cheat_change_coefficient_or_allowance_after_the_fact(self):
        cal, hold = make_stretch_fixture()
        # Changing published reading rate fails pin.
        doc = json.loads(COEFF_BYTES.decode("utf-8"))
        doc["simple"]["read_prose"]["range"] = ["250", "300"]
        with self.assertRaisesRegex(ValueError, "pin mismatch"):
            tm.judge(cal, hold, None, json.dumps(doc).encode("utf-8"))
        # Setting an allowance below an observed holdout episode fails holdout (Rule 2).
        hdoc = json.loads(hold.decode("utf-8"))
        he = Fraction(hdoc["span_end"])
        hdoc["episodes"].append(ep("e9992", "complex", he, he + 120, class_name="planning"))
        hdoc["span_end"] = f"{(he + 120).numerator}/{(he + 120).denominator}"
        hdoc["event_count"] = len(hdoc["episodes"])
        low_allow = coeffs_with_allowances(planning=60)
        res = tm.judge(cal, enc(hdoc), run_bytes([ep("e0", "complex", 0, 30, class_name="planning")]), low_allow)
        self.assertEqual(res["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertFalse(res["holdout"]["passed"])
        # Changing an allowance changes input_digests["coefficients"] while preserving coefficients_pin.
        high_allow = coeffs_with_allowances(planning=300)
        res_hi = tm.judge(cal, enc(hdoc), run_bytes([ep("e0", "complex", 0, 30, class_name="planning")]), high_allow)
        self.assertEqual(res_hi["verdict"], tm.VERDICT_WITHIN_ALLOWANCES)
        self.assertNotEqual(res["input_digests"]["coefficients"], res_hi["input_digests"]["coefficients"])
        self.assertEqual(res["input_digests"]["coefficients_pin"], res_hi["input_digests"]["coefficients_pin"])

    def test_cheat_numbers_as_text_with_exponent_and_duplicate_json_keys(self):
        cal, hold = make_stretch_fixture()
        # Text with exponent just above 360,000 s is parsed exactly (> 360,000 -> above, NOT within).
        exp_above = run_bytes([ep("e0", "wait", "0", "3.6000000000000001e5")], span_start="0", span_end="3.6000000000000001e5")
        res = tm.judge(cal, hold, exp_above, COEFF_BYTES)
        self.assertEqual(res["verdict"], tm.VERDICT_ABOVE)
        self.assertEqual(res["estimate"]["upper"], Fraction(36000000000000001, 100000000000))
        # Absurd exponent is refused.
        exp_bomb = run_bytes([ep("e0", "wait", "0", "1e9999")], span_start="0", span_end="1e9999")
        with self.assertRaisesRegex(ValueError, "exponent out of bounds"):
            tm.judge(cal, hold, exp_bomb, COEFF_BYTES)
        # Duplicate JSON key is refused.
        dup_json = (
            '{"format":"m600-k2-agent-run/1","event_count":2,"event_count":1,"lost_events":0,'
            f'"source_digest":"{SRC_PLAY}","span_start":0,"span_end":1,'
            '"episodes":[{"event_id":"e0","kind":"wait","start":0,"end":1}]}'
        ).encode("utf-8")
        with self.assertRaisesRegex(ValueError, "duplicate JSON key"):
            tm.judge(cal, hold, dup_json, COEFF_BYTES)


class DesignTracesBoundariesAndExampleTests(unittest.TestCase):
    """All six design traces, 359,999/360,000/360,001 boundaries, 900-commit example, CLI, hygiene."""

    def test_six_design_traces(self):
        cal, hold = make_stretch_fixture()
        # 1. Bulk typing: 250 key_code + 1 device_change + 1 routine_prep -> [108/5, 1512/5].
        bulk = run_bytes([
            ep("e0", "device_change", 0, 1, count=1, panel="editor", function="script", orbit="O33"),
            ep("e1", "routine_prep", 1, 2, count=1, panel="editor", function="script", orbit="O33"),
            ep("e2", "key", 2, 10, stratum="code", count=250, panel="editor", function="script", orbit="O33"),
        ])
        r1 = tm.judge(cal, hold, bulk, COEFF_BYTES)
        self.assertEqual((r1["estimate"]["lower"], r1["estimate"]["upper"]), (Fraction(108, 5), Fraction(1512, 5)))
        # 2. Correction: 40 + 12 + 15 = 67 key_prose + 1 routine_prep -> [164/25, 412/5].
        corr = run_bytes([
            ep("e0", "key", 0, 10, stratum="prose", count=40, panel="reference", function="file", orbit="global"),
            ep("e1", "routine_prep", 10, 12, count=1, panel="reference", function="file", orbit="global"),
            ep("e2", "key", 12, 16, stratum="prose", count=12, panel="reference", function="file", orbit="global"),
            ep("e3", "key", 16, 20, stratum="prose", count=15, panel="reference", function="file", orbit="global"),
        ])
        r2 = tm.judge(cal, hold, corr, COEFF_BYTES)
        self.assertEqual((r2["estimate"]["lower"], r2["estimate"]["upper"]), (Fraction(164, 25), Fraction(412, 5)))
        # 3. Two overlapping waits: [10, 25] and [18, 30] -> union 20 s (15 preview + 5 filter).
        waits = run_bytes([
            ep("e0", "wait", 10, 25, panel="preview", function="preview", orbit="O28"),
            ep("e1", "wait", 18, 30, panel="focus_layer.editor", function="filter", orbit="O28"),
        ])
        r3 = tm.judge(cal, hold, waits, COEFF_BYTES)
        self.assertEqual((r3["estimate"]["lower"], r3["estimate"]["upper"]), (Fraction(20), Fraction(20)))
        self.assertEqual(r3["estimate"]["by_panel"]["preview"]["upper"], Fraction(15))
        self.assertEqual(r3["estimate"]["by_panel"]["focus_layer.editor"]["upper"], Fraction(5))
        # 4. Five-page preview + revisit: 1,150 prose words + 4 points + 5 routine_preps -> [1196/5, 2872/7].
        prev_eps = [
            ep("e0", "read_prose", 0, 10, count=200, panel="preview", function="preview", orbit="O20"),
            ep("e1", "point", 10, 12, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e2", "routine_prep", 12, 14, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e3", "read_prose", 14, 24, count=200, panel="preview", function="preview", orbit="O20"),
            ep("e4", "point", 24, 26, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e5", "routine_prep", 26, 28, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e6", "read_prose", 28, 38, count=200, panel="preview", function="preview", orbit="O20"),
            ep("e7", "point", 38, 40, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e8", "routine_prep", 40, 42, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e9", "read_prose", 42, 52, count=200, panel="preview", function="preview", orbit="O20"),
            ep("e10", "point", 52, 54, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e11", "routine_prep", 54, 56, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e12", "read_prose", 56, 66, count=200, panel="preview", function="preview", orbit="O20"),
            ep("e13", "routine_prep", 66, 68, count=1, panel="preview", function="preview", orbit="O20"),
            ep("e14", "read_prose", 68, 76, count=150, panel="preview", function="preview", orbit="O20"),
        ]
        r4 = tm.judge(cal, hold, run_bytes(prev_eps), COEFF_BYTES)
        self.assertEqual((r4["estimate"]["lower"], r4["estimate"]["upper"]), (Fraction(1196, 5), Fraction(2872, 7)))
        # 5. Failed branch retained and charged in full.
        fb = run_bytes([
            ep("e0", "key", 0, 10, stratum="code", count=100, branch="failed", panel="editor", orbit="O15"),
            ep("e1", "point", 10, 12, count=1, branch="failed", panel="preview", orbit="O15"),
            ep("e2", "wait", 12, 22, branch="failed", panel="preview", orbit="O15"),
            ep("e3", "key", 22, 25, stratum="code", count=2, branch="main", panel="editor", orbit="O15"),
        ])
        r5 = tm.judge(cal, hold, fb, COEFF_BYTES)
        self.assertEqual((r5["estimate"]["failed_branch"]["lower"], r5["estimate"]["failed_branch"]["upper"]), (Fraction(94, 5), Fraction(263, 2)))
        self.assertEqual((r5["estimate"]["lower"], r5["estimate"]["upper"]), (Fraction(474, 25), Fraction(1339, 10)))
        # 6. Entirely new reasoning class -> unlisted, unbounded, not provable.
        nr = run_bytes([
            ep("e0", "key", 0, 20, stratum="prose", count=50),
            ep("e1", "complex", 20, 40, class_name="novel_invariant_discovery"),
        ])
        r6 = tm.judge(cal, hold, nr, COEFF_BYTES)
        self.assertEqual(r6["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertEqual(r6["estimate"]["unsupported_classes"], ["unlisted"])
        self.assertTrue(math.isinf(r6["estimate"]["upper"]))

    def test_boundaries_359999_360000_360001_and_above(self):
        cal, hold = make_stretch_fixture(with_observed_debugging=True)
        # debugging calibrated [60, 90] + contiguous wait W -> L=60+W, U=90+W.
        cases = [
            (Fraction(359_909), Fraction(359_969), Fraction(359_999), tm.VERDICT_WITHIN),
            (Fraction(359_910), Fraction(359_970), Fraction(360_000), tm.VERDICT_WITHIN),
            (Fraction(359_910) + Fraction(1, 1000), Fraction(359_970) + Fraction(1, 1000),
             Fraction(360_000) + Fraction(1, 1000), tm.VERDICT_NOT_PROVABLE),
            (Fraction(359_911), Fraction(359_971), Fraction(360_001), tm.VERDICT_NOT_PROVABLE),
            (Fraction(359_941), Fraction(360_001), Fraction(360_031), tm.VERDICT_ABOVE),
        ]
        for w, exp_l, exp_u, exp_v in cases:
            with self.subTest(exp_u=exp_u):
                played = run_bytes([ep("e0", "complex", 0, 60, class_name="debugging"), ep("e1", "wait", 60, 60 + w)])
                res = tm.judge(cal, hold, played, COEFF_BYTES)
                self.assertEqual((res["estimate"]["lower"], res["estimate"]["upper"]), (exp_l, exp_u))
                self.assertEqual(res["verdict"], exp_v)

    def test_900_commit_example_null_vs_example_allowances(self):
        cal, hold = make_stretch_fixture()
        eps: list[dict] = [
            ep("e0", "key", 0, 1, stratum="prose", count=1000, panel="reference", function="file", orbit="global"),
            ep("e1", "key", 1, 2, stratum="code", count=2000, panel="editor", function="script", orbit="global"),
        ]
        idx, t = 2, 2
        for i in range(900):
            orb = f"O{i % 35:02d}"
            eps.append(ep(f"e{idx}", "key", t, t + 1, stratum="code", count=30, panel="editor", function="operation", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "point", t + 1, t + 2, count=2, panel="preview", function="operation", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "press", t + 2, t + 3, count=2, panel="preview", function="operation", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "device_change", t + 3, t + 4, count=2, panel="preview", function="operation", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "routine_prep", t + 4, t + 5, count=4, panel="preview", function="operation", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "read_prose", t + 5, t + 6, count=150, panel="preview", function="preview", orbit=orb)); idx += 1
            eps.append(ep(f"e{idx}", "wait", t + 6, t + 11, panel="preview", function="preview", orbit=orb)); idx += 1
            t += 11
        # Thinking episodes: 1 planning (4 h example), 5 original_script_design (2 h), 35 buffer_end_reasoning (1 h).
        eps.append(ep(f"e{idx}", "complex", t, t + 1, class_name="planning", panel="reference", orbit="global")); idx += 1; t += 1
        for _ in range(5):
            eps.append(ep(f"e{idx}", "complex", t, t + 1, class_name="original_script_design", panel="editor", orbit="global")); idx += 1; t += 1
        for i in range(35):
            eps.append(ep(f"e{idx}", "complex", t, t + 1, class_name="buffer_end_reasoning", panel="canvas", orbit=f"O{i:02d}")); idx += 1; t += 1
        played = run_bytes(eps)

        # (a) Shipped coefficients (allowances = null) -> not provable.
        res_null = tm.judge(cal, hold, played, COEFF_BYTES)
        self.assertEqual(res_null["verdict"], tm.VERDICT_NOT_PROVABLE)
        self.assertTrue(math.isinf(res_null["estimate"]["upper"]))
        self.assertEqual(res_null["estimate"]["unsupported_classes"], ["buffer_end_reasoning", "original_script_design", "planning"])

        # (b) With example allowances (4 h = 14400 s, 2 h = 7200 s, 1 h = 3600 s):
        # Allowance subtotal: 1*14400 + 5*7200 + 35*3600 = 176,400 s = 49 h.
        # Simple + waits subtotal: L = 40380 + 1800*0.20 = 40740 s; U = 681840/7 + 1800*0.30 = 685620/7 s (~97945.71 s).
        # Combined U = 685620/7 + 176400 = 1920420/7 s (~274345.71 s = ~76.21 h <= 100 h).
        ex_coeffs = coeffs_with_allowances(planning=14400, original_script_design=7200, buffer_end_reasoning=3600)
        res_allow = tm.judge(cal, hold, played, ex_coeffs)
        self.assertEqual(res_allow["verdict"], tm.VERDICT_WITHIN_ALLOWANCES)
        self.assertEqual(res_allow["allowance_hours"], Fraction(49))
        self.assertEqual(res_allow["estimate"]["lower"], Fraction(40_740))
        self.assertEqual(res_allow["estimate"]["upper"], Fraction(1_920_420, 7))

    def test_cli_stretch_only_within_and_error_exit_codes(self):
        cal, hold = make_stretch_fixture()
        played = run_bytes([ep("e0", "point", 0, 2, count=2)])
        cli = [sys.executable, "-B", str(FOLDER / "time_model.py")]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cal_p, hold_p, play_p, out_p = root / "cal.json", root / "hold.json", root / "play.json", root / "out.json"
            cal_p.write_bytes(cal)
            hold_p.write_bytes(hold)
            play_p.write_bytes(played)
            # Without played -> exit 1, verdict not provable.
            p0 = subprocess.run([*cli, str(cal_p), str(hold_p)], capture_output=True, text=True, timeout=60)
            self.assertEqual(p0.returncode, 1, p0.stderr)
            self.assertIn("Verdict: not provable", p0.stdout)
            # With played -> exit 0, verdict within 100 hours, valid JSON with module digest.
            p1 = subprocess.run([*cli, str(cal_p), str(hold_p), str(play_p), "-o", str(out_p)], capture_output=True, text=True, timeout=60)
            self.assertEqual(p1.returncode, 0, p1.stderr)
            self.assertIn(tm.LABEL, p1.stdout)
            out_doc = json.loads(out_p.read_text(encoding="utf-8"))
            self.assertEqual(out_doc["verdict"], tm.VERDICT_WITHIN)
            self.assertEqual(len(out_doc["input_digests"]["module"]), 64)
            # Malformed file -> exit 2.
            bad_p = root / "bad.json"
            bad_p.write_bytes(b"{}")
            p2 = subprocess.run([*cli, str(bad_p), str(hold_p)], capture_output=True, text=True, timeout=60)
            self.assertEqual(p2.returncode, 2)

    def test_coefficients_allowances_null_and_file_hygiene(self):
        doc = json.loads(COEFF_BYTES.decode("utf-8"))
        for cls, spec in doc["thinking"].items():
            self.assertIsNone(spec["allowance_seconds"], cls)
            self.assertEqual(spec["source"], "owner's allowance", cls)
        for path in (
            FOLDER / "time_model.py",
            FOLDER / "time_coefficients.json",
            FOLDER / "owner_stretch.md",
            Path(__file__).resolve(),
        ):
            raw = path.read_bytes()
            self.assertTrue(raw.isascii(), path.name)
            self.assertNotIn(b"\r", raw, path.name)
            if path.parent == FOLDER:
                self.assertIsNone(re.search(rb"\b[A-Za-z]:[\\/](?!/)|\\Users\\|/home/", raw), path.name)


if __name__ == "__main__":
    unittest.main()
