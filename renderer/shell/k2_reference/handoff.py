"""Build the matched-pictures and statement handoff JSON for `c600-k2-judge unit`.

Usage: python -B renderer/shell/k2_reference/handoff.py UNIT_FOLDER --out FILE [--stream FILE] [--choices FILE] [--table FILE]
Standard library only. Writes nothing into UNIT_FOLDER; never replaces an existing FILE.
"""
from __future__ import annotations

import argparse, json, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import pictures, record, statements  # noqa: E402

FORMAT = "c600-k2-handoff-1"


def _find_record(unit_folder: Path, rows: list[dict]) -> tuple[Path | None, Path | None]:
    cfg_path = unit_folder / "unit.json"
    if not cfg_path.is_file():
        return None, None
    try:
        cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        rec_dir, unit_name = Path(cfg["record"]["folder"]), str(cfg["unit"])
    except (OSError, ValueError, KeyError, TypeError):
        return None, None
    kept = next((r for r in reversed(rows) if r.get("kind") == "record" and r.get("state") == "kept"), None)
    seg = kept.get("segment", 1) if isinstance(kept, dict) else 1
    prefix = f"{unit_name.replace('/', '.')}.evidence-{seg}-"
    if rec_dir.is_dir():
        for cand in sorted(rec_dir.glob(f"{prefix}*")):
            if (cand / "stream.jsonl").is_file() and (cand / "choices.jsonl").is_file():
                return cand / "stream.jsonl", cand / "choices.jsonl"
    return None, None


def build_handoff(unit_folder: Path, *, stream: Path | None = None, choices: Path | None = None,
                  table: Path | None = None, uncertainty_ns: int = pictures.UNCERTAINTY_NS) -> dict:
    ev_dir = unit_folder / "evidence" if (unit_folder / "evidence" / "log-1.jsonl").is_file() else unit_folder
    if not (ev_dir / "log-1.jsonl").is_file():
        raise pictures.StreamError("evidence log is missing")
    try:
        rows, _, torn = record.read(ev_dir)
        if torn:
            raise pictures.StreamError("evidence log has a cut line")
    except record.Damaged:
        raise pictures.StreamError("evidence log is damaged") from None
    unit_name = next((r.get("pins", {}).get("unit") for r in rows if r.get("kind") == "began"), None)
    if type(unit_name) is not str or not unit_name:
        raise pictures.StreamError("unit name is missing from evidence log")
    if stream is None and choices is None:
        stream, choices = _find_record(unit_folder, rows)
    matched = pictures.match_unit(unit_folder, stream=stream, choices=choices, uncertainty_ns=uncertainty_ns)
    seen = [r for r in rows if r.get("kind") == "seen"]
    if len(seen) != len(matched):
        raise pictures.StreamError("seen row count disagrees with matched pictures")
    pics = []
    for row, item in zip(seen, matched):
        journal = row.get("journal")
        if not (isinstance(journal, list) and len(journal) == 2 and type(journal[0]) is int and journal[0] >= 0 and type(journal[1]) is str):
            raise pictures.StreamError("seen row is missing valid journal prefix")
        pics.append({"frame": item["frame"], "image": item["image"], "journal": journal,
                     "launch": item["launch"], "look": item["look"], "reason": item["reason"]})
    want = table or (unit_folder / "wanted.json" if (unit_folder / "wanted.json").is_file() else None)
    return {"format": FORMAT, "pictures": pics, "statement": statements.read_unit(unit_folder, want) if want else None, "unit": unit_name}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Write the K2 matched-pictures and statement handoff JSON.")
    ap.add_argument("unit_folder", type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--stream", type=Path, default=None)
    ap.add_argument("--choices", type=Path, default=None)
    ap.add_argument("--table", type=Path, default=None)
    ap.add_argument("--uncertainty-ns", type=int, default=pictures.UNCERTAINTY_NS)
    args = ap.parse_args(argv)
    try:
        if not args.unit_folder.is_dir():
            raise pictures.StreamError("unit folder does not exist")
        pictures.write_output(args.unit_folder, args.out, build_handoff(
            args.unit_folder, stream=args.stream, choices=args.choices, table=args.table, uncertainty_ns=args.uncertainty_ns))
    except (pictures.StreamError, ValueError) as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 2
    except Exception as exc:
        sys.stderr.write(f"error: {type(exc).__name__}\n")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
