"""The d03 suites' rehearsal on a GitHub-hosted runner: what stands in for the private repository and the run's agents.

tools/cloud/windows/rehearse.ps1 runs this file with the engine environment's Python after setup, on the runner only.
Nothing here is secret, and nothing here is the real run's: the sealed list is synthetic (ids zz-synth-*), and a
local bare repository, file:///C:/m600/rehearsal/private.git, stands in for the owner's private one, so no deploy key
and no private repository reach the runner, whose logs are public.

Commands (each writes into DIR, a work tree of that bare repository, and touches nothing else):
  seed    DIR --tree run|rerun --run-id ID   the synthetic sealed list and batch-1 (five units, READY)
  batch2  DIR --tree ... --run-id ID         batch-2 in a wrong format, with READY (the agent's next push)
  end     DIR --tree ... --run-id ID         END (the agent's last push)
  sealed-sha                                 the decoded list's SHA-256, which rehearse.ps1 sends as metadata
  verdict DIR --tree ... --run-id ID --code N --logs DIR [--temp DIR ...] [--key DIR]
          the rehearsal's verdict on a fresh checkout of the bare repository's main: exit 0 when the run went as a
          run of these units must go, else 1, with one line per check that failed.

Standard library only. Public English text only.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import json
import re
import sys
from pathlib import Path

SEALED_PATH = "adr-d03/sealed/rehearsal.json.gz.b64"
SYNTH = "zz-synth-"
# One defect planted in u03's copy of the data (a word of the ladder's marks) and one clean run; select() takes the one
# at seed modulo two among those that fit the unit, in id order.
DEFECTS = {"format": "magic600-d03-defects/1", "defects": [
    {"id": SYNTH + "1", "profile": "novice", "fixture": "lv3-residual",
     "change": [{"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "shut"}]},
    {"id": SYNTH + "2", "profile": "any", "fixture": None, "change": []},
]}
BATCH_FORMAT = "m600-d03-batch/1"
SCRIPT_FORMAT = "magic600-d03-unit-script/1"
# The five units of batch-1: u01 plays a clean unit in the chrome lane; u02 is sealed, so the runner decodes the list
# for it, on a fixture that is not built (the driver exits 3); u03 is sealed and plays its planted copy headless; u04
# plays the window lane, which a runner without a GPU may fail; r01 is refused, as no J0 inputs are uploaded.
UNITS = [
    {"id": "u01", "kind": "solve", "profile": "novice", "fixture": "lv5-wanted", "script": "scripts/u01.json",
     "seed": 7001, "lane": "chrome", "sealed": False},
    {"id": "u02", "kind": "solve", "profile": "novice", "fixture": "lv4-protect", "script": "scripts/u02.json",
     "seed": 7003, "lane": "chrome", "sealed": True},
    {"id": "u03", "kind": "solve", "profile": "novice", "fixture": "lv3-residual", "script": "scripts/u03.json",
     "seed": 7002, "lane": "chrome", "sealed": True},
    {"id": "u04", "kind": "solve", "profile": "researcher", "fixture": "lj1-cap", "script": "scripts/u04.json",
     "seed": 7004, "lane": "window", "sealed": False},
    {"id": "r01", "kind": "reach", "script": "scripts/r01.json", "names": "names.json", "sealed": False},
]
STEPS = [{"wait_ms": 1500}, {"chord": "Escape", "dump": True}, {"wait_ms": 500}]
PLAYED = ("u01", "u03", "u04")
EXPECTED = {
    "u01": r"pass|fail: exit \d+",
    "u02": r"not built",
    "u03": r"pass|fail: exit \d+",
    "u04": r"pass|fail: exit \d+|not run",
    "r01": re.escape("refused: the unit could not start"),
}


def sealed_bytes() -> bytes:
    """The decoded list, byte for byte: its SHA-256 is fixed, so rehearse.ps1 can send it as metadata before setup."""
    return (json.dumps(DEFECTS, indent=1, sort_keys=True) + "\n").encode("utf-8")


def sealed_sha() -> str:
    return hashlib.sha256(sealed_bytes()).hexdigest()


def run_folder(root: Path, tree: str, run_id: str) -> Path:
    if tree not in ("run", "rerun"):
        raise ValueError("--tree is run or rerun")
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,80}", run_id):
        raise ValueError("--run-id is 1 to 80 of A-Z, a-z, 0-9, ., _ and -")
    return root / "adr-d03" / tree / run_id


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def write_json(path: Path, doc) -> None:
    write(path, json.dumps(doc, indent=1) + "\n")


def seed(root: Path, tree: str, run_id: str) -> None:
    """The sealed list as the real one is stored (gzip -9n, then base64 on one line) and batch-1 with READY."""
    packed = gzip.compress(sealed_bytes(), compresslevel=9, mtime=0)
    write(root / SEALED_PATH, base64.b64encode(packed).decode("ascii") + "\n")
    batch = run_folder(root, tree, run_id) / "batch-1"
    write_json(batch / "manifest.json", {"format": BATCH_FORMAT, "batch": 1, "units": UNITS})
    for unit in UNITS:
        if unit["kind"] == "solve":
            name = f"{unit['profile']}/{unit['fixture']}"
            write_json(batch / unit["script"], {"format": SCRIPT_FORMAT, "unit": name, "attempt": 1, "steps": STEPS,
                                                "note": "the rehearsal's unit: a few keys, no task"})
        else:
            write_json(batch / unit["script"], {"note": "the rehearsal's reach unit, refused before it runs"})
    write_json(batch / "names.json", {"note": "the rehearsal's reach unit names nothing"})
    write(batch / "READY", "ready\n")


def batch2(root: Path, tree: str, run_id: str) -> None:
    batch = run_folder(root, tree, run_id) / "batch-2"
    write_json(batch / "manifest.json", {"format": "m600-d03-batch/0", "batch": 2, "units": UNITS[:1]})
    write(batch / "READY", "ready\n")


def end(root: Path, tree: str, run_id: str) -> None:
    write(run_folder(root, tree, run_id) / "END", "end\n")


def text_of(path: Path) -> str:
    try:
        return path.read_bytes().decode("utf-8", "replace")
    except OSError:
        return ""


def verdict(root: Path, tree: str, run_id: str, code: int, logs: Path, temps: list[Path], key: Path | None) -> list[str]:
    """The checks a run of batch-1, batch-2 and END must pass; answers the failed ones (none: the rehearsal passed)."""
    bad: list[str] = []
    run = run_folder(root, tree, run_id)
    if code != 1:
        bad.append(f"the watch ended with {code}, not 1 (failed or refused units, and no script error)")
    one = run / "batch-1"
    done = text_of(one / "DONE")
    summary = text_of(one / "results" / "summary.txt").splitlines()
    if done.startswith("\ufeff") or (summary and summary[0].startswith("\ufeff")):
        bad.append("batch-1's DONE or summary.txt starts with a BOM")
    head = re.fullmatch(r"batch 1: 5 units, (\d) passed, 0 answered, 1 not built, (\d) not run, (\d) failed or refused",
                        done.strip())
    if not head or sum(int(head.group(i)) for i in (1, 2, 3)) != 4 or int(head.group(3)) < 1:
        bad.append(f"batch-1/DONE reads {done.strip()!r}")
    if not summary or summary[0] != done.strip():
        bad.append("summary.txt's first line is not DONE's")
    lines = {}
    for line in summary[1:]:
        m = re.fullmatch(r"([a-z0-9-]+) (solve|reach) (\d+) s: (.+)", line)
        if m:
            lines[m.group(1)] = (m.group(2), m.group(4))
    for unit in UNITS:
        got = lines.get(unit["id"])
        if got is None or got[0] != unit["kind"] or not re.fullmatch(EXPECTED[unit["id"]], got[1]):
            bad.append(f"summary.txt's line for {unit['id']} is {got!r}")
    if len(summary) != 6:
        bad.append(f"summary.txt has {len(summary)} lines, not 6")
    for unit in UNITS[:4]:
        folder = one / "results" / unit["id"]
        for name in ("out/solve-test.json", "unit.log", "unit.log.err"):
            if not (folder / name).is_file():
                bad.append(f"batch-1/results/{unit['id']}/{name} is missing")
        record = text_of(folder / "out" / "solve-test.json")
        if unit["id"] == "u02" and '"not_built"' not in record:
            bad.append("u02's record does not say not_built")
        if unit["id"] in PLAYED and '"script_sha256"' in record:
            script = (one / unit["script"]).read_bytes() if (one / unit["script"]).is_file() else b""
            if hashlib.sha256(script).hexdigest() not in record:
                bad.append(f"{unit['id']}'s record holds another script_sha256 than the pushed script's")
    # A refusal says only that in the results; its reason is in the run's own log.
    if "unit r01 not started: J0 reach inputs were not uploaded" not in text_of(logs / "run.log"):
        bad.append("run.log does not give r01's reason")
    two = run / "batch-2"
    if "refused: format is not m600-d03-batch/1" not in text_of(two / "results" / "summary.txt"):
        bad.append("batch-2 was not refused for its format")
    if not (two / "DONE").is_file():
        bad.append("batch-2 has no DONE")
    if not (run / "END").is_file():
        bad.append("END is missing")
    if (run / "batch-3").exists():
        bad.append("a batch-3 exists")
    report = text_of(run / "report.json")
    if SYNTH + "1" not in report:
        bad.append("report.json is missing or does not name the planted defect")
    for folder in (one, two, logs):
        for path in sorted(folder.rglob("*")) if folder.is_dir() else []:
            if path.is_file() and SYNTH in text_of(path):
                bad.append(f"{path.name} under {folder.name} names a synthetic defect: only the report may")
                break
    for temp in temps:
        left = sorted(p.name for p in temp.glob("m600-*.json")) if temp.is_dir() else []
        if left:
            bad.append(f"the run user's TEMP keeps {left}")
    if key is not None and (key / "id_ed25519").exists():
        bad.append("a deploy key file exists")
    return bad


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("command", choices=("seed", "batch2", "end", "sealed-sha", "verdict"))
    parser.add_argument("dir", nargs="?", type=Path)
    parser.add_argument("--tree", choices=("run", "rerun"))
    parser.add_argument("--run-id")
    parser.add_argument("--code", type=int)
    parser.add_argument("--logs", type=Path)
    parser.add_argument("--temp", type=Path, action="append", default=[])
    parser.add_argument("--key", type=Path)
    args = parser.parse_args(argv)
    if args.command == "sealed-sha":
        print(sealed_sha())
        return 0
    if args.dir is None or args.tree is None or args.run_id is None:
        parser.error(f"{args.command} needs DIR, --tree and --run-id")
    if args.command == "verdict":
        if args.code is None or args.logs is None:
            parser.error("verdict needs --code and --logs")
        bad = verdict(args.dir, args.tree, args.run_id, args.code, args.logs, args.temp, args.key)
        for line in bad:
            print(f"rehearsal: {line}")
        print("rehearsal: the d03 run went as it must" if not bad else f"rehearsal: {len(bad)} check(s) failed")
        return 0 if not bad else 1
    {"seed": seed, "batch2": batch2, "end": end}[args.command](args.dir, args.tree, args.run_id)
    return 0


if __name__ == "__main__":
    sys.exit(main())
