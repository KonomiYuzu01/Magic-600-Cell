"""Tests for renderer/shell/k2_reference/pictures.py and statements.py.

Covers every 'What must never happen' guard (undelivered frame, wrong device/surface/launch,
later of two possible frames, zero clock offset, damaged/cut stream, repeated task text,
and private paths in outputs or errors), plus positive matching, notation reading, and CLI rules.
Standard library only; no window, no network, no machine-speed dependence.
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
if str(FOLDER) not in sys.path:
    sys.path.insert(0, str(FOLDER))

import record  # noqa: E402

TASKS = json.loads((FOLDER / "tasks.json").read_text(encoding="utf-8"))
BRIEF = {task["id"]: task["brief"] for task in TASKS["tasks"]}
PRIVATE_RE = re.compile(r"[A-Za-z]:[\\/](?!/)|\\Users\\|/Users/|/home/|private_secret_dir_99")


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def canon(value: object) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")


def fake_png(tag: bytes = b"A") -> bytes:
    raw = zlib.compress(b"\0" + (tag * 3)[:3])
    chunks = (
        (b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)),
        (b"IDAT", raw),
        (b"IEND", b""),
    )
    return b"\x89PNG\r\n\x1a\n" + b"".join(
        struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
        for kind, data in chunks
    )


def write_chain(path: Path, header: dict, bodies: list[dict], *, cut_newline: bool = False) -> bytes:
    head = canon(header)
    lines = [head]
    prev = sha(head)
    for n, body in enumerate(bodies, 1):
        line = canon({"body": body, "n": n, "prev": prev})
        lines.append(line)
        prev = sha(line)
    raw = b"\n".join(lines) + (b"" if cut_newline else b"\n")
    path.write_bytes(raw)
    return raw


def write_evidence_log(folder: Path, rows_in: list[dict]) -> None:
    folder.mkdir(parents=True, exist_ok=True)
    before = ""
    out = []
    for n, fields in enumerate(rows_in, 1):
        row = {"before": before, "n": n, "at": 1700000000.0 + n, **fields}
        line = json.dumps(row, allow_nan=False).encode("ascii") + b"\n"
        before = sha(line)
        out.append(line)
    (folder / "log-1.jsonl").write_bytes(b"".join(out))


def make_header(fmt: str, unit: str = "run1/M5/1") -> dict:
    return {
        "attempt": sha(b"run1.M5.1.evidence-1"),
        "build": "a" * 64,
        "fixture": "b" * 64,
        "format": fmt,
        "unit": unit,
    }


def make_unit(
    root: Path,
    stream_bodies: list[dict],
    seen_entries: list[dict],
    *,
    choices_bodies: list[dict] | None = None,
    unit_name: str = "run1/M5/1",
    finish_text: str | None = None,
    wanted: dict | None = None,
    cut_stream: bool = False,
) -> Path:
    unit_dir = root / "unit"
    ev = unit_dir / "evidence"
    frames_dir = ev / "frames"
    frames_dir.mkdir(parents=True, exist_ok=True)

    log_rows = [{"kind": "began", "active": 0.0, "pins": {"unit": unit_name}}]
    auto_choices = []
    seq_by_launch: dict[int, int] = {}
    last_at: dict[int, int] = {}
    for idx, entry in enumerate(seen_entries, 1):
        png_bytes = fake_png(f"{idx}".encode("ascii"))
        digest = sha(png_bytes)
        (frames_dir / f"{digest}.png").write_bytes(png_bytes)
        seen_row = {
            "kind": "seen",
            "active": float(idx),
            "frame": digest,
            "journal": [0, sha(b"")],
            "previews": entry.get("previews", 0),
        }
        for key in ("capture", "device", "surface", "launch", "copy"):
            if key in entry:
                seen_row[key] = entry[key]
        log_rows.append(seen_row)
        launch = entry.get("launch", 1)
        seq_by_launch[launch] = seq_by_launch.get(launch, 0) + 1
        cap = entry.get("capture")
        base_at = (cap[1] + 500_000) if isinstance(cap, list) and len(cap) == 2 else last_at.get(launch, 0) + 1_000_000
        look_at = entry.get("look_at", max(last_at.get(launch, 0), base_at))
        last_at[launch] = look_at
        auto_choices.append({
            "at": look_at,
            "frame": digest,
            "from": "driver",
            "kind": "look",
            "launch": launch,
            "look": idx,
            "previews": entry.get("previews", 0),
            "row": len(log_rows),
            "seq": seq_by_launch[launch],
        })

    if finish_text is not None:
        log_rows.append({"kind": "decision", "active": 10.0, "what": "call", "name": "finish", "given": {"statement": finish_text}, "ids": ["t1"]})
        log_rows.append({"kind": "end", "active": 10.0, "reason": "finish", "class": "finished", "note": finish_text})
        log_rows.append({"kind": "result", "active": 10.0, "reason": "finish", "class": "finished", "note": finish_text})

    write_evidence_log(ev, log_rows)
    write_chain(unit_dir / "stream.jsonl", make_header("c600-k2-evidence-1", unit_name), stream_bodies, cut_newline=cut_stream)
    write_chain(
        unit_dir / "choices.jsonl",
        make_header("c600-k2-choices-1", unit_name),
        auto_choices if choices_bodies is None else choices_bodies,
    )
    if wanted is not None:
        (unit_dir / "wanted.json").write_bytes(canon(wanted) + b"\n")
    return unit_dir


def host_launch(
    launch: int,
    events: list[dict],
    *,
    start_at: int = 10_000_000,
    end_at: int = 900_000_000,
    lost: int = 0,
    include_stop: bool = True,
    include_exit: bool = True,
) -> list[dict]:
    rows = [{
        "at": start_at,
        "from": "driver",
        "kind": "launch",
        "launch": launch,
        "nonce": f"{launch:064x}",
        "seq": 1,
    }]
    hseq = 0
    for ev in events:
        hseq += 1
        rows.append({"from": "host", "launch": launch, "seq": hseq, **ev})
    if include_stop:
        hseq += 1
        rows.append({"at": end_at - 1_000_000, "from": "host", "kind": "stop", "launch": launch, "lost": lost, "seq": hseq})
    if include_exit:
        rows.append({"at": end_at, "code": 0, "from": "driver", "kind": "exit", "launch": launch, "seq": 2})
    return rows


def frame_row(at: int, *, epoch: int = 1, surface: int = 1, gen: int = 1, seq_no: int = 1, order: int = 1, previews: int = 0) -> dict:
    return {
        "actions": 3,
        "at": at,
        "epoch": epoch,
        "frame": seq_no,
        "id": surface,
        "kind": "frame",
        "order": order,
        "previews": previews,
        "row": gen,
        "state": f"{seq_no:064x}",
    }


def delivery_row(at: int, *, epoch: int = 1, surface: int = 1, gen: int = 1, seq_no: int = 1) -> dict:
    return {
        "at": at,
        "epoch": epoch,
        "frame": seq_no,
        "id": surface,
        "kind": "delivery",
        "row": gen,
    }


def past_row(at: int, *, epoch: int = 1, surface: int = 1, gen: int = 1, seq_no: int = 1, order: int = 2) -> dict:
    return {
        "at": at,
        "epoch": epoch,
        "frame": seq_no,
        "id": surface,
        "kind": "past",
        "order": order,
        "row": gen,
        "state": f"{order + 100:064x}",
    }


class NeverTests(unittest.TestCase):
    """Every condition in TASK.md 'What must never happen'."""

    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()

    def _pictures(self):
        import pictures  # noqa: PLC0415
        return pictures

    def _statements(self):
        import statements  # noqa: PLC0415
        return statements

    def test_never_matches_submitted_but_undelivered_frame(self) -> None:
        pictures = self._pictures()
        # Case A: only one frame submitted before capture, never delivered.
        stream_a = host_launch(1, [frame_row(100_000_000, seq_no=1)])
        unit_a = make_unit(self.tmp / "a", stream_a, [{"capture": [200_000_000, 205_000_000]}])
        res_a = pictures.match_unit(unit_a)
        self.assertEqual(len(res_a), 1)
        self.assertIsNone(res_a[0]["frame"])
        self.assertTrue(res_a[0]["reason"])

        # Case B: F1 delivered, then F2 submitted (never delivered) before capture ends.
        stream_b = host_launch(1, [
            frame_row(100_000_000, seq_no=1),
            delivery_row(110_000_000, seq_no=1),
            frame_row(190_000_000, seq_no=2),
        ])
        unit_b = make_unit(self.tmp / "b", stream_b, [{"capture": [200_000_000, 205_000_000]}])
        res_b = pictures.match_unit(unit_b)
        self.assertEqual(len(res_b), 1)
        self.assertIsNone(res_b[0]["frame"])
        self.assertTrue(res_b[0]["reason"])

    def test_never_matches_frame_of_another_device_surface_or_launch(self) -> None:
        pictures = self._pictures()
        # Another launch: launch 1 delivered a frame; launch 2 took a picture with no frame delivered in launch 2.
        stream_launch = (
            host_launch(1, [frame_row(100_000_000, seq_no=1), delivery_row(110_000_000, seq_no=1)], start_at=10_000_000, end_at=150_000_000)
            + host_launch(2, [], start_at=160_000_000, end_at=900_000_000)
        )
        unit_launch = make_unit(self.tmp / "launch", stream_launch, [{"launch": 2, "capture": [250_000_000, 255_000_000]}])
        res_l = pictures.match_unit(unit_launch)
        self.assertIsNone(res_l[0]["frame"])

        # Another surface: only surface 1 delivered, capture expects surface 2; also two surfaces active with none named.
        stream_s1 = host_launch(1, [frame_row(100_000_000, surface=1, seq_no=1), delivery_row(110_000_000, surface=1, seq_no=1)])
        unit_s1 = make_unit(self.tmp / "s1", stream_s1, [{"surface": 2, "capture": [250_000_000, 255_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_s1)[0]["frame"])

        stream_s2 = host_launch(1, [
            frame_row(100_000_000, surface=1, seq_no=1), delivery_row(110_000_000, surface=1, seq_no=1),
            frame_row(120_000_000, surface=2, seq_no=1), delivery_row(130_000_000, surface=2, seq_no=1),
        ])
        unit_s2 = make_unit(self.tmp / "s2", stream_s2, [{"capture": [250_000_000, 255_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_s2)[0]["frame"])

        # Another device: only device epoch 1 delivered, capture expects device 2; also two devices active with none named.
        stream_d1 = host_launch(1, [frame_row(100_000_000, epoch=1, seq_no=1), delivery_row(110_000_000, epoch=1, seq_no=1)])
        unit_d1 = make_unit(self.tmp / "d1", stream_d1, [{"device": 2, "capture": [250_000_000, 255_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_d1)[0]["frame"])

        stream_d2 = host_launch(1, [
            frame_row(100_000_000, epoch=1, seq_no=1), delivery_row(110_000_000, epoch=1, seq_no=1),
            frame_row(120_000_000, epoch=2, seq_no=1), delivery_row(130_000_000, epoch=2, seq_no=1),
        ])
        unit_d2 = make_unit(self.tmp / "d2", stream_d2, [{"capture": [250_000_000, 255_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_d2)[0]["frame"])

    def test_never_picks_later_of_two_possible_frames(self) -> None:
        pictures = self._pictures()
        # Capture spans F2's submission and delivery: both F1 and F2 could be on screen.
        stream = host_launch(1, [
            frame_row(100_000_000, seq_no=1),
            delivery_row(110_000_000, seq_no=1),
            frame_row(200_000_000, seq_no=2),
            delivery_row(210_000_000, seq_no=2),
        ])
        for cap in ([195_000_000, 215_000_000], [195_000_000, 202_000_000], [202_000_000, 215_000_000]):
            with self.subTest(cap=cap):
                unit = make_unit(self.tmp / f"two_{cap[0]}_{cap[1]}", stream, [{"capture": cap}])
                res = pictures.match_unit(unit)
                self.assertIsNone(res[0]["frame"])
                self.assertTrue(res[0]["reason"])

    def test_never_matches_only_with_zero_clock_offset(self) -> None:
        pictures = self._pictures()
        u = pictures.UNCERTAINTY_NS
        self.assertGreater(u, 0)
        # Left edge: delivery_1 == capture_before (would match only with offset 0).
        stream_l = host_launch(1, [
            frame_row(100_000_000, seq_no=1),
            delivery_row(200_000_000, seq_no=1),
            frame_row(400_000_000, seq_no=2),
            delivery_row(410_000_000, seq_no=2),
        ])
        unit_l = make_unit(self.tmp / "edge_l", stream_l, [{"capture": [200_000_000, 205_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_l)[0]["frame"])

        # Right edge: next frame submitted 1 ns after capture_after (would match only with offset 0).
        stream_r = host_launch(1, [
            frame_row(100_000_000, seq_no=1),
            delivery_row(110_000_000, seq_no=1),
            frame_row(205_000_001, seq_no=2),
            delivery_row(220_000_000, seq_no=2),
        ])
        unit_r = make_unit(self.tmp / "edge_r", stream_r, [{"capture": [200_000_000, 205_000_000]}])
        self.assertIsNone(pictures.match_unit(unit_r)[0]["frame"])

        # Passing zero or negative uncertainty must be refused.
        with self.assertRaises(ValueError):
            pictures.match_unit(unit_l, uncertainty_ns=0)

    def test_never_gives_matches_on_damaged_or_cut_stream(self) -> None:
        pictures = self._pictures()
        good_events = [frame_row(100_000_000, seq_no=1), delivery_row(110_000_000, seq_no=1)]
        cap = [{"capture": [200_000_000, 205_000_000]}]

        # 1. Cut mid-line (no trailing newline).
        u_cut_nl = make_unit(self.tmp / "cut_nl", host_launch(1, good_events), cap, cut_stream=True)
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(u_cut_nl)

        # 2. Cut after a whole line (missing stop / exit).
        u_no_stop = make_unit(self.tmp / "no_stop", host_launch(1, good_events, include_stop=False, include_exit=False), cap)
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(u_no_stop)

        # 3. Host lost rows (stop.lost > 0).
        u_lost = make_unit(self.tmp / "lost", host_launch(1, good_events, lost=1), cap)
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(u_lost)

        # 4. Broken hash chain (tampered byte in stream).
        u_tamper = make_unit(self.tmp / "tamper", host_launch(1, good_events), cap)
        raw = (u_tamper / "stream.jsonl").read_bytes()
        (u_tamper / "stream.jsonl").write_bytes(raw.replace(b'"order":1', b'"order":2', 1))
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(u_tamper)

        # 5. Delivery without preceding frame.
        u_orphan = make_unit(self.tmp / "orphan", host_launch(1, [delivery_row(110_000_000, seq_no=1)]), cap)
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(u_orphan)

        # 6. CLI exits non-zero and writes no output file.
        out = self.tmp / "should_not_exist.json"
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = pictures.main([str(u_no_stop), "--out", str(out)])
        self.assertNotEqual(code, 0)
        self.assertFalse(out.exists())
        self.assertIsNone(PRIVATE_RE.search(err.getvalue()))

    def test_a_lost_tail_leaves_only_the_pictures_before_it(self) -> None:
        pictures = self._pictures()
        events = [frame_row(100_000_000, seq_no=1), delivery_row(110_000_000, seq_no=1), {"at": 600_000_000, "kind": "press", "id": 1}]
        rows = host_launch(1, events, lost=9)
        rows[-2]["seq"] += 9
        # The last capture ends when the last row that arrived was written, and a later frame may be among the lost ones.
        cap = [{"capture": [200_000_000, 205_000_000]}, {"capture": [590_000_000, 600_000_000]}]
        early, late = pictures.match_unit(make_unit(self.tmp / "tail", rows, cap))
        self.assertEqual((early["frame"]["sequence"], early["reason"]), (1, None))
        self.assertEqual((late["frame"], late["reason"]), (None, "the host lost its rows from here on"))
        # The rows that are missing are as many as the host says, and no other reader of the stream takes a loss.
        for more in (1, -1):
            rows[-2]["seq"] += more
            with self.assertRaises(pictures.StreamError):
                pictures.match_unit(make_unit(self.tmp / f"miscounted{more}", rows, cap))
            rows[-2]["seq"] -= more
        with self.assertRaises(pictures.StreamError):
            pictures.parse_stream(self.tmp / "tail/unit/stream.jsonl")

    def test_never_counts_repeated_task_text_as_said(self) -> None:
        statements = self._statements()
        # M5: solver repeats M5 brief verbatim (which contains "in that layer" and "cell 1").
        m5_table = {
            "task": "M5",
            "items": [
                {"name": "place", "kind": "notation", "expected": "@O30.C3.acd"},
                {"name": "in_layer", "kind": "boolean", "expected": True, "cues": ["layer"]},
            ],
        }
        m5_res = statements.read_statement(BRIEF["M5"], m5_table, task_text=BRIEF["M5"])
        self.assertEqual({r["item"]: r["verdict"] for r in m5_res}, {"place": "not said", "in_layer": "not said"})

        # M9: solver repeats M9 brief verbatim (which contains "claim R01" and "same result").
        m9_table = {
            "task": "M9",
            "items": [
                {"name": "R01", "kind": "status", "claim": "R01", "expected": "reproduced"},
            ],
        }
        m9_res = statements.read_statement(BRIEF["M9"], m9_table, task_text=BRIEF["M9"])
        self.assertEqual(m9_res[0]["verdict"], "not said")

        # M8: solver repeats M8 brief verbatim (which contains "C58").
        m8_table = {
            "task": "M8",
            "items": [
                {"name": "pair", "kind": "pair", "expected": ["C58", "C92"]},
                {"name": "n_before", "kind": "number", "role": "before", "expected": 58},
                {"name": "n_after", "kind": "number", "role": "after", "expected": 58},
            ],
        }
        m8_res = statements.read_statement(BRIEF["M8"], m8_table, task_text=BRIEF["M8"])
        self.assertEqual({r["item"]: r["verdict"] for r in m8_res}, {"pair": "not said", "n_before": "not said", "n_after": "not said"})

        # M11: solver repeats custom task prompt containing help phrase.
        prompt = "Tell me what Rank does: counts caps around it less one."
        m11_table = {
            "task": "M11",
            "items": [{"name": "help", "kind": "help", "control": "Rank", "expected": ["caps around it", "less one"]}],
        }
        m11_res = statements.read_statement(prompt, m11_table, task_text=prompt)
        self.assertEqual(m11_res[0]["verdict"], "not said")

    def test_never_leaks_private_path_in_output_or_error(self) -> None:
        secret_root = self.tmp / "private_secret_dir_99"
        secret_root.mkdir()
        unit = make_unit(
            secret_root,
            host_launch(1, [frame_row(100_000_000, seq_no=1), delivery_row(110_000_000, seq_no=1)]),
            [{"capture": [200_000_000, 205_000_000]}],
            finish_text="Piece Q is at @O30.C3.acd and is in the second layer.",
            wanted={
                "task": "M5",
                "items": [
                    {"name": "place", "kind": "notation", "expected": "@O30.C3.acd"},
                    {"name": "in_layer", "kind": "boolean", "expected": True, "cues": ["layer"]},
                ],
            },
        )
        out_ok = secret_root / "out_ok.json"
        out_existing = secret_root / "exists.json"
        out_existing.write_text("keep", encoding="utf-8")
        out_inside = unit / "inside.json"
        missing = secret_root / "no_such_unit"

        for script in ("pictures.py", "statements.py"):
            for idx, args in enumerate((
                [str(unit), "--out", str(out_ok.with_name(f"ok_{script}.json"))],
                [str(missing), "--out", str(secret_root / f"m_{script}.json")],
                [str(unit), "--out", str(out_existing)],
                [str(unit), "--out", str(out_inside)],
            )):
                proc = subprocess.run(
                    [sys.executable, "-B", str(FOLDER / script), *args],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    timeout=30,
                )
                combined = proc.stdout + "\n" + proc.stderr
                self.assertIsNone(PRIVATE_RE.search(combined), f"{script} case {idx}: {combined!r}")
                if idx == 0:
                    self.assertEqual(proc.returncode, 0, combined)
                    written = (secret_root / f"ok_{script}.json").read_text(encoding="utf-8")
                    self.assertIsNone(PRIVATE_RE.search(written), written)
                else:
                    self.assertNotEqual(proc.returncode, 0, f"{script} case {idx} should fail")
        self.assertEqual(out_existing.read_text(encoding="utf-8"), "keep")
        self.assertFalse(out_inside.exists())


class PicturesBehaviorTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()

    def test_unique_match_with_past_and_missing_capture_interval(self) -> None:
        import pictures  # noqa: PLC0415

        stream = host_launch(1, [
            frame_row(100_000_000, seq_no=1, order=1, previews=0),
            delivery_row(110_000_000, seq_no=1),
            frame_row(300_000_000, seq_no=2, order=2, previews=1),
            delivery_row(310_000_000, seq_no=2),
            past_row(311_000_000, seq_no=2, order=1),
            frame_row(500_000_000, seq_no=3, order=3, previews=0),
            delivery_row(510_000_000, seq_no=3),
        ])
        unit = make_unit(self.tmp, stream, [
            {"capture": [200_000_000, 205_000_000]},
            {"capture": [400_000_000, 405_000_000], "previews": 1},
            {},  # no capture interval on stream clock -> must be null
        ])
        before_files = sorted(p.relative_to(unit).as_posix() for p in unit.rglob("*"))
        out = self.tmp / "matched.json"
        self.assertEqual(pictures.main([str(unit), "--out", str(out)]), 0)
        after_files = sorted(p.relative_to(unit).as_posix() for p in unit.rglob("*"))
        self.assertEqual(before_files, after_files)

        raw = out.read_bytes()
        data = json.loads(raw.decode("utf-8"))
        self.assertEqual(raw, canon(data) + b"\n")
        self.assertEqual(len(data), 3)
        self.assertEqual(data[0]["frame"]["sequence"], 1)
        self.assertEqual((data[0]["frame"]["device"], data[0]["frame"]["surface"], data[0]["frame"]["generation"]), (1, 1, 1))
        self.assertEqual(data[0]["frame"]["past"], [])
        self.assertIsNone(data[0]["reason"])
        self.assertEqual(data[1]["frame"]["sequence"], 2)
        self.assertEqual(data[1]["frame"]["past"], [{"order": 1, "state": f"{101:064x}"}])
        self.assertIsNone(data[2]["frame"])
        self.assertIn("capture", data[2]["reason"])

    def test_a_picture_of_a_copy_belongs_to_the_copy_that_was_open(self) -> None:
        import pictures  # noqa: PLC0415

        def copy(number: int, shown_at: int, stop_at: int) -> list[dict]:
            rows = [frame_row(shown_at, order=number), delivery_row(shown_at + 10_000_000), {"at": stop_at, "kind": "stop", "lost": 0}]
            return [{"from": "host", "launch": 1 << 32 | number, "seq": seq, **row} for seq, row in enumerate(rows, 1)]

        def look(at: int, of_copy: bool = True) -> dict:
            return {"capture": [at, at + 5_000_000], **({"copy": True} if of_copy else {})}

        main = host_launch(1, [frame_row(50_000_000, order=9), delivery_row(60_000_000)])
        looks = [look(200_000_000), look(350_000_000), look(500_000_000), look(760_000_000, False)]
        for name, first_stops, wanted in (("after", 300_000_000, [1, None, 2, 9]), ("beside", 600_000_000, [1, 1, None, 9])):
            with self.subTest(name):
                stream = main[:-2] + copy(1, 100_000_000, first_stops) + copy(2, 400_000_000, 700_000_000) + main[-2:]
                found = pictures.match_unit(make_unit(self.tmp / name, stream, looks))
                self.assertEqual([row["frame"] and row["frame"]["order"] for row in found], wanted)
                self.assertTrue(all(row["reason"] for row in found if row["frame"] is None))
                self.assertEqual([row["launch"] for row in found if row["frame"]], [no if no == 9 else 1 << 32 | no for no in wanted if no][:-1] + [1])
        cut = main[:-2] + copy(1, 100_000_000, 300_000_000)[:-1] + main[-2:]
        with self.assertRaises(pictures.StreamError):
            pictures.match_unit(make_unit(self.tmp / "cut", cut, looks))


class StatementsBehaviorTests(unittest.TestCase):
    def test_m5_notation_negation_and_conflict(self) -> None:
        import statements  # noqa: PLC0415

        table = {
            "task": "M5",
            "items": [
                {"name": "place", "kind": "notation", "expected": "@O30.C3.acd"},
                {"name": "in_layer", "kind": "boolean", "expected": False, "cues": ["layer"]},
            ],
        }
        # Clean answer with from/to and negative boolean.
        text = "Piece Q moved from @O30.C3.bad to @O30.C3.acd. That place is not in the second layer."
        res = {r["item"]: r for r in statements.read_statement(text, table, task_text=BRIEF["M5"])}
        self.assertEqual(res["place"]["verdict"], "said")
        s, e = res["place"]["place"]
        self.assertEqual(text[s:e], "@O30.C3.acd")
        self.assertEqual(res["in_layer"]["verdict"], "said")

        # Negation is not a claim: negating the wrong place leaves the right one clear; negating the right one alone is not said.
        t_neg = "Q is not at @O30.C3.bad; it is at @O30.C3.acd."
        r_neg = {r["item"]: r for r in statements.read_statement(t_neg, table, task_text=BRIEF["M5"])}
        self.assertEqual(r_neg["place"]["verdict"], "said")
        t_only_neg = "Q is not at @O30.C3.acd."
        r_only = {r["item"]: r for r in statements.read_statement(t_only_neg, table, task_text=BRIEF["M5"])}
        self.assertEqual(r_only["place"]["verdict"], "not said")

        # Two different places in one sentence -> unclear.
        t_two = "Q is at @O30.C3.acd or @O30.C3.bad, and it is in the layer and not in the layer."
        r_two = {r["item"]: r for r in statements.read_statement(t_two, table, task_text=BRIEF["M5"])}
        self.assertEqual(r_two["place"]["verdict"], "unclear")
        self.assertEqual(r_two["in_layer"]["verdict"], "unclear")

        # Wrong place and wrong boolean -> said otherwise; piece name without @ is not a position.
        t_wrong = "Q is at @O30.C3.bad and it is in the second layer."
        r_wrong = {r["item"]: r for r in statements.read_statement(t_wrong, table, task_text=BRIEF["M5"])}
        self.assertEqual(r_wrong["place"]["verdict"], "said otherwise")
        self.assertEqual(r_wrong["in_layer"]["verdict"], "said otherwise")

        t_piece = "Piece O30.C3.acd moved."
        r_piece = {r["item"]: r for r in statements.read_statement(t_piece, table, task_text=BRIEF["M5"])}
        self.assertEqual(r_piece["place"]["verdict"], "not said")

        # Full corner-letters-v1 address form is recognized.
        addr = f"Magic600.Position|corner-letters-v1|{'0' * 64}|@O30.C3.acd"
        r_addr = {r["item"]: r for r in statements.read_statement(f"Q is at {addr}.", table, task_text=BRIEF["M5"])}
        self.assertEqual(r_addr["place"]["verdict"], "said")

    def test_m8_pair_and_n_before_after(self) -> None:
        import statements  # noqa: PLC0415

        table = {
            "task": "M8",
            "items": [
                {"name": "pair", "kind": "pair", "expected": ["C58(ad)(bc)", "C92(0ca)"]},
                {"name": "n_before", "kind": "number", "role": "before", "expected": 1234},
                {"name": "n_after", "kind": "number", "role": "after", "expected": 800},
            ],
        }
        text = "I chose repair C58(ad)(bc) C92(0ca) C58(ad)(bc). N went from 1,234 to 800."
        res = {r["item"]: r for r in statements.read_statement(text, table, task_text=BRIEF["M8"])}
        self.assertEqual((res["pair"]["verdict"], res["n_before"]["verdict"], res["n_after"]["verdict"]), ("said", "said", "said"))

        # Wrong numbers and conflicting pairs.
        t_bad = "I chose C58(ad)(bc) C92(0ca) or C58(acb) C101(0ab). Before N was 1,200; after N was 800."
        r_bad = {r["item"]: r for r in statements.read_statement(t_bad, table, task_text=BRIEF["M8"])}
        self.assertEqual((r_bad["pair"]["verdict"], r_bad["n_before"]["verdict"], r_bad["n_after"]["verdict"]), ("unclear", "said otherwise", "said"))

    def test_m9_claims_and_status(self) -> None:
        import statements  # noqa: PLC0415

        table = {
            "task": "M9",
            "items": [
                {"name": "R01", "kind": "status", "claim": "R01", "expected": "pass"},
                {"name": "R02", "kind": "status", "claim": "R02", "expected": "fail"},
            ],
        }
        text = "Claim R01 passed and reproduced with the same bytes; claim R02 failed."
        table2 = {
            "task": "M9",
            "items": [
                {"name": "R01_verdict", "kind": "status", "claim": "R01", "expected": "pass"},
                {"name": "R01_repro", "kind": "status", "claim": "R01", "expected": "same"},
                {"name": "R02", "kind": "status", "claim": "R02", "expected": "fail"},
            ],
        }
        res = {r["item"]: r for r in statements.read_statement(text, table2, task_text=BRIEF["M9"])}
        self.assertEqual((res["R01_verdict"]["verdict"], res["R01_repro"]["verdict"], res["R02"]["verdict"]), ("said", "said", "said"))

        t_conflict = "Claim R01 passed and failed. Claim R02 did not fail."
        r_c = {r["item"]: r for r in statements.read_statement(t_conflict, table, task_text=BRIEF["M9"])}
        self.assertEqual((r_c["R01"]["verdict"], r_c["R02"]["verdict"]), ("unclear", "not said"))

    def test_m9_verdict_beside_the_sentence_that_names_the_claim(self) -> None:
        import statements  # noqa: PLC0415

        table = {"task": "M9", "items": [{"name": "verdict", "kind": "status", "expected": "pass"}]}
        for text, wanted in (
            ("I ran the check of claim R01 twice. The verdict is pass.", "said"),
            ("I ran the check of claim R01 twice. The verdict is fail.", "said otherwise"),
            ("I ran the check of claim R01 twice.", "not said"),
        ):
            self.assertEqual(statements.read_statement(text, table, task_text=BRIEF["M9"])[0]["verdict"], wanted, text)

    def test_m11_help_meaning(self) -> None:
        import statements  # noqa: PLC0415

        table = {
            "task": "M11",
            "items": [{
                "name": "help",
                "kind": "help",
                "control": "Rank",
                "expected": ["number of caps", "less one"],
                "alternatives": [["resets the view"], ["rotates the puzzle"]],
            }],
        }
        self.assertEqual(
            statements.read_statement("The help says Rank gives the number of caps around a place, less one.", table, task_text=BRIEF["M11"])[0]["verdict"],
            "said",
        )
        self.assertEqual(
            statements.read_statement("The help says Rank does not give the number of caps less one.", table, task_text=BRIEF["M11"])[0]["verdict"],
            "not said",
        )
        self.assertEqual(
            statements.read_statement("The help says Rank resets the view.", table, task_text=BRIEF["M11"])[0]["verdict"],
            "said otherwise",
        )
        self.assertEqual(
            statements.read_statement("The help says Rank gives the number of caps less one or resets the view.", table, task_text=BRIEF["M11"])[0]["verdict"],
            "unclear",
        )

    def test_files_are_ascii_lf_and_run_without_pythonutf8(self) -> None:
        for name in ("pictures.py", "statements.py"):
            raw = (FOLDER / name).read_bytes()
            self.assertTrue(raw.isascii(), name)
            self.assertNotIn(b"\r", raw, name)
            self.assertIsNone(PRIVATE_RE.search(raw.decode("ascii")), name)
        env = {k: v for k, v in os.environ.items() if k != "PYTHONUTF8"}
        env["PYTHONUTF8"] = "0"
        proc = subprocess.run(
            [sys.executable, "-B", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import pictures, statements", str(FOLDER)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)


if __name__ == "__main__":
    unittest.main()
