"""Judge a finished EJ unit. Keep the two reader files and state results in a private directory."""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import handoff

ROOT = Path(__file__).resolve().parents[3]
MENU = ROOT / "research/jumbling/fixtures/wj-I_a.json"


def load(path):
    return json.loads(path.read_bytes()) if path.is_file() else None


def collect(folder, work, fixtures, checker, facts):
    """Reserve each journal before running it. Keep failures and earlier results even if the input set shrinks."""
    cache = work / "checks"
    cache.mkdir(exist_ok=True)
    if folder.is_dir():
        sessions = {}
        for child in folder.iterdir():
            if not child.is_dir():
                continue
            session = child / "session" if (child / "session").is_dir() else child
            with (session / "journal").open("rb") as journal:
                key = hashlib.file_digest(journal, "sha256").hexdigest()
            if key in sessions:
                raise ValueError("duplicate journal")
            sessions[key] = session
        for key, session in sorted(sessions.items()):
            attempt = cache / key
            if attempt.is_dir():
                continue
            attempt.mkdir()
            result = attempt / "result.json"
            done = subprocess.run([fixtures, "hidden", "--assets", ROOT / "assets", "--menu", MENU, "--session", session,
                                   "--checker", checker, "--seal", facts["documents"]["checker"], "--closed", facts["closed"],
                                   "--out", result], capture_output=True, check=False)
            if done.returncode == 0 and result.is_file():
                (attempt / "completed").write_bytes(hashlib.sha256(result.read_bytes()).digest())
    answers = []
    for attempt in sorted(p for p in cache.iterdir() if p.is_dir()):
        seal, result = attempt / "completed", attempt / "result.json"
        data = result.read_bytes() if result.is_file() else b""
        valid = data and seal.is_file() and seal.read_bytes() == hashlib.sha256(data).digest()
        answers.append(json.loads(data) if valid else None)
    return answers


def judge(args, packet, temp, stage):
    given, result = temp / "handoff.json", temp / stage
    given.write_text(json.dumps(packet, ensure_ascii=False), encoding="utf-8")
    call = [args.judge, "unit", args.unit, "--start", args.start, "--out", result, "--handoff", given]
    code = subprocess.run(call, capture_output=True).returncode
    if code not in (0, 2, 4):
        raise ValueError("no judge result")
    return code, result


def run(args):
    # Resolve the same sibling runtime that the fixtures program starts, before reserving any journal.
    for key in ("judge", "fixtures"):
        program = shutil.which(str(getattr(args, key)))
        if not program:
            print(f"Unprovable. Cannot find the --{key} executable.")
            return 4
        setattr(args, key, Path(program).resolve())
    runtime = "c600-shell-runtime.exe" if sys.platform == "win32" else "c600-shell-runtime"
    if not shutil.which(str(args.fixtures.with_name(runtime))):
        print("Unprovable. Cannot find c600-shell-runtime beside the fixtures executable.")
        return 4
    cfg = load(args.unit / "unit.json") or {}
    world = Path(cfg.get("world", args.unit / "world"))
    for path in [args.work, args.out]:
        if any(path.resolve().is_relative_to(p.resolve()) for p in [args.unit, world, args.states]):
            raise ValueError("output inside an input")
    args.work.mkdir(parents=True, exist_ok=True)
    packet = handoff.build_handoff(args.unit)
    readers = [load(args.work / f"reader-{i}.json") for i in (1, 2)]
    view = next((r["view"] for r in readers if isinstance(r, dict) and "view" in r), None)
    packet["ej"] = {"finder_model": args.finder, "view": view, "readers": readers, "states": [],
                    "settle": load(args.work / "settle.json")}
    parts = args.work / "parts.json"
    if parts.exists():
        packet["ej"]["parts"] = load(parts)
    with tempfile.TemporaryDirectory(dir=args.work) as folder:
        temp = Path(folder)
        code, result = judge(args, packet, temp, "before.json")
        before = load(result)
        facts = before.get("facts") or {}
        docs = facts.get("documents", {})
        required = {"plan", "checker", "document", "views", "report"}
        for pair in packet["ej"].get("parts") or []:
            if isinstance(pair, list) and pair and pair[0] == "rule":
                required.add("rule")
        if facts.get("counterexample"):
            required.add("rule")
        if (before.get("task_judge") == "EJ" and before["end"] == "finish" and before["general"] == "Passed"
                and required <= docs.keys()):
            checker = world / facts["files"]["checker"]
            packet["ej"]["states"] = collect(args.states, args.work, args.fixtures, checker, facts)
            code, result = judge(args, packet, temp, "after.json")
        with args.out.open("xb") as out:
            out.write(result.read_bytes())
        report = load(result)
        print(report["verdict"])
        for issue in report["missing"] + report["reasons"]:
            print(issue)
        if not args.states.is_dir():
            print("Missing states directory")
        if None in packet["ej"]["states"]:
            print("A checker run has no result.json")
        return code


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("unit", type=Path)
    for option in ["start", "states", "work", "judge", "fixtures", "out"]:
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--finder", default="claude-opus-5-6")
    args = parser.parse_args(argv)
    if args.out.exists():
        print("Choose a new output file")
        return 64
    try:
        return run(args)
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        print("Unprovable. Cannot read the unit, run a checker or assemble the private results.")
        return 4


if __name__ == "__main__":
    raise SystemExit(main())
