"""Tests for renderer/shell/k2_reference/handoff.py (the Python step between pictures.py/statements.py and c600-k2-judge unit).

Standard library only; no window, no network.
"""
from __future__ import annotations

import hashlib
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

PRIVATE_RE = re.compile(r"[A-Za-z]:[\\/](?!/)|\\Users\\|/Users/|/home/|handoff_secret_dir_88")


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
    path.parent.mkdir(parents=True, exist_ok=True)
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
        "attempt": sha(f"{unit.replace('/', '.')}.evidence-1".encode()),
        "build": "a" * 64,
        "fixture": "b" * 64,
        "format": fmt,
        "unit": unit,
    }


def host_launch(launch: int, events: list[dict], *, start_at: int = 10_000_000, end_at: int = 900_000_000) -> list[dict]:
    rows = [{"at": start_at, "from": "driver", "kind": "launch", "launch": launch, "nonce": f"{launch:064x}", "seq": 1}]
    for hseq, ev in enumerate(events, 1):
        rows.append({"from": "host", "launch": launch, "seq": hseq, **ev})
    rows.append({"at": end_at - 1_000_000, "from": "host", "kind": "stop", "launch": launch, "lost": 0, "seq": len(events) + 1})
    rows.append({"at": end_at, "code": 0, "from": "driver", "kind": "exit", "launch": launch, "seq": 2})
    return rows


def frame_row(at: int, *, seq_no: int = 1, order: int = 1) -> dict:
    return {
        "actions": 3, "at": at, "epoch": 1, "frame": seq_no, "id": 1, "kind": "frame",
        "order": order, "previews": 0, "row": 1, "state": f"{seq_no:064x}",
    }


def delivery_row(at: int, *, seq_no: int = 1) -> dict:
    return {"at": at, "epoch": 1, "frame": seq_no, "id": 1, "kind": "delivery", "row": 1}


def make_unit(
    root: Path,
    *,
    unit_name: str = "run1/M5/1",
    disjoint: bool = False,
    finish_text: str | None = None,
    wanted: dict | None = None,
    cut_stream: bool = False,
) -> Path:
    unit_dir = root / "unit"
    ev = unit_dir / "evidence"
    frames_dir = ev / "frames"
    frames_dir.mkdir(parents=True, exist_ok=True)

    png_bytes = fake_png(b"1")
    digest = sha(png_bytes)
    (frames_dir / f"{digest}.png").write_bytes(png_bytes)
    jhash = sha(b"prefix")

    stream_bodies = host_launch(1, [frame_row(100_000_000, seq_no=1), delivery_row(110_000_000, seq_no=1)])
    choices_bodies = [{
        "at": 210_000_000, "frame": digest, "from": "driver", "kind": "look",
        "launch": 1, "look": 1, "previews": 0, "row": 2, "seq": 1,
    }]

    if disjoint:
        rec_root = root / "records"
        seg_dir = rec_root / f"{unit_name.replace('/', '.')}.evidence-1-{'0' * 32}"
        stream_path, choices_path = seg_dir / "stream.jsonl", seg_dir / "choices.jsonl"
    else:
        stream_path, choices_path = unit_dir / "stream.jsonl", unit_dir / "choices.jsonl"

    stream_raw = write_chain(stream_path, make_header("c600-k2-evidence-1", unit_name), stream_bodies, cut_newline=cut_stream)
    choices_raw = write_chain(choices_path, make_header("c600-k2-choices-1", unit_name), choices_bodies)
    ends_raw = canon({"format": "c600-k2-ends-1"}) + b"\n"
    (ev / "ends-1.json").write_bytes(ends_raw)

    log_rows = [
        {"kind": "began", "active": 0.0, "pins": {"unit": unit_name}},
        {"kind": "seen", "active": 1.0, "frame": digest, "journal": [42, jhash], "previews": 0, "capture": [200_000_000, 205_000_000]},
        {"kind": "record", "active": 2.0, "state": "kept", "segment": 1, "solves": ["session"], "counts": {"looks": 1, "deliveries": 0, "decisions": 0, "presses": 0},
         "files": {"stream": [len(stream_raw), sha(stream_raw)], "choices": [len(choices_raw), sha(choices_raw)], "ends": [len(ends_raw), sha(ends_raw)]}},
    ]
    if finish_text is not None:
        log_rows.append({"kind": "decision", "active": 3.0, "what": "call", "name": "finish", "given": {"statement": finish_text}, "ids": ["t1"]})
        log_rows.append({"kind": "end", "active": 3.0, "reason": "finish", "class": "finished", "note": finish_text})
        log_rows.append({"kind": "result", "active": 3.0, "reason": "finish", "class": "finished", "note": finish_text})
    write_evidence_log(ev, log_rows)

    if disjoint:
        (unit_dir / "unit.json").write_text(json.dumps({"unit": unit_name, "record": {"folder": str(rec_root)}}), encoding="utf-8")
    if wanted is not None:
        (unit_dir / "wanted.json").write_bytes(canon(wanted) + b"\n")
    return unit_dir


class HandoffTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()

    def test_builds_handoff_with_pictures_journal_and_statement(self) -> None:
        import handoff  # noqa: PLC0415

        unit = make_unit(
            self.tmp / "ok",
            finish_text="Piece Q is at @O30.C3.acd and is in the second layer.",
            wanted={
                "task": "M5",
                "items": [
                    {"name": "place", "kind": "notation", "expected": "@O30.C3.acd"},
                    {"name": "in_layer", "kind": "boolean", "expected": True, "cues": ["layer"]},
                ],
            },
        )
        out = self.tmp / "handoff.json"
        self.assertEqual(handoff.main([str(unit), "--out", str(out)]), 0)
        raw = out.read_bytes()
        data = json.loads(raw.decode("utf-8"))
        self.assertEqual(raw, canon(data) + b"\n")
        self.assertEqual(data["format"], "c600-k2-handoff-1")
        self.assertEqual(data["unit"], "run1/M5/1")
        self.assertEqual(len(data["pictures"]), 1)
        self.assertEqual(data["pictures"][0]["frame"]["sequence"], 1)
        self.assertEqual(data["pictures"][0]["journal"], [42, sha(b"prefix")])
        self.assertEqual({r["item"]: r["verdict"] for r in data["statement"]}, {"place": "said", "in_layer": "said"})

    def test_resolves_disjoint_record_folder_from_unit_json(self) -> None:
        import handoff  # noqa: PLC0415

        unit = make_unit(self.tmp / "disjoint", unit_name="run1/M1/1", disjoint=True)
        out = self.tmp / "disjoint_handoff.json"
        self.assertEqual(handoff.main([str(unit), "--out", str(out)]), 0)
        data = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(data["unit"], "run1/M1/1")
        self.assertIsNone(data["statement"])
        self.assertEqual(data["pictures"][0]["frame"]["sequence"], 1)

    def test_refuses_damaged_stream_overwrite_and_private_paths(self) -> None:
        secret = self.tmp / "handoff_secret_dir_88"
        secret.mkdir()
        unit = make_unit(secret, cut_stream=True)
        good = make_unit(secret / "good")
        existing = secret / "exists.json"
        existing.write_text("keep", encoding="utf-8")

        for args in (
            [str(unit), "--out", str(secret / "bad.json")],
            [str(good), "--out", str(existing)],
            [str(good), "--out", str(good / "inside.json")],
            [str(secret / "missing"), "--out", str(secret / "none.json")],
        ):
            proc = subprocess.run(
                [sys.executable, "-B", str(FOLDER / "handoff.py"), *args],
                capture_output=True,
                text=True,
                encoding="utf-8",
                timeout=30,
            )
            self.assertNotEqual(proc.returncode, 0, args)
            self.assertIsNone(PRIVATE_RE.search(proc.stdout + "\n" + proc.stderr), proc.stderr)
        self.assertEqual(existing.read_text(encoding="utf-8"), "keep")

    def test_file_is_ascii_lf_without_private_paths(self) -> None:
        raw = (FOLDER / "handoff.py").read_bytes()
        self.assertTrue(raw.isascii())
        self.assertNotIn(b"\r", raw)
        self.assertIsNone(PRIVATE_RE.search(raw.decode("ascii")))
        env = {k: v for k, v in os.environ.items() if k != "PYTHONUTF8"}
        env["PYTHONUTF8"] = "0"
        proc = subprocess.run(
            [sys.executable, "-B", "-c", "import sys; sys.path.insert(0, sys.argv[1]); import handoff", str(FOLDER)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)

    def test_the_judge_knows_every_end_of_the_driver(self) -> None:
        """`unit.rs` names the ends by the solver and the product itself. Every other one is Unprovable there, so an end that the
        driver learns later is never taken for one of these."""
        import driver

        source = (ROOT / "rust" / "c600-k2-judge" / "src" / "unit.rs").read_text(encoding="utf-8")
        table = source.split("const SHORT", 1)[1].split("];", 1)[0]
        # An end may stand there by the name of its constant.
        texts = dict(re.findall(r'const ([A-Z_]+): &str = "([^"]+)";', source))
        rows = re.findall(r'\((?:"([^"]+)"|([A-Z_]+)), "([^"]+)"\)', table)
        named = {(text or texts[constant], kind) for text, constant, kind in rows}
        ends = {(reason, kind) for reason, (kind, _) in driver.REASONS.items()}
        self.assertEqual(named, {end for end in ends if end[1] in ("solver", "product")})
        self.assertEqual({reason for reason, kind in ends if kind == "finished"}, {"finish"})


if __name__ == "__main__":
    unittest.main()
