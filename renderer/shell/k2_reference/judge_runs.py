"""Judges the units that rehearse.py played, and puts each verdict into the report beside them.

    python -B renderer/shell/k2_reference/judge_runs.py PLAYED... --judge EXE [--start FOLDER]

PLAYED is an `--out` folder of rehearse.py or a folder over some of them, and EXE is `c600-k2-judge`. Each played unit of the tasks that
have a judge of their own (JUDGED) is judged against the start facts it was played from. Its verdict, the first line of the task that does
not hold and the judge's reason go into `report.md`, in a line of their own under the unit's heading, in the place of an older one. Nothing
is written into the unit's own folder. The finish statement of M9 is read for the verdict, and that of M5 for what the judge found at the
end, so M5 is judged twice. The answer is 0 if every unit passed, 1 if one did not, and 2 if there is none. Standard library only.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import check  # noqa: E402
import facts  # noqa: E402
import handoff  # noqa: E402
import private_record  # noqa: E402
from driver import Stop, fault  # noqa: E402

JUDGED = tuple(f"M{number}" for number in range(1, 12))
MARK = "- judge: "


def wanted(task: str, said: dict | None = None) -> dict | None:
    """The table that the finish statement of a task is read with (statements.py), or None where the task asks for no answer, or none
    that is known yet. M5's holds what the judge `said` of the end: where Q is, by the name that the program writes, and its layer."""
    if task == "M9":
        return {"task": task, "items": [{"name": "verdict", "kind": "status", "expected": "pass"}]}
    end = (said or {}).get("facts") or {}
    if task != "M5" or not end.get("name"):
        return None
    inside = end["in_layer"]
    return {"task": task, "items": [
        {"name": f"place {end['place']}", "kind": "notation", "expected": end["name"]},
        {"name": f"in the layer: {'yes' if inside else 'no'}", "kind": "boolean", "expected": inside, "cues": ["layer"]}]}


def fits(judge: Path, program: Path, found: dict) -> None:
    """Lets the judge replay the two solves that every build holds, and tells it what the program is as it is `found` by its own files (facts.py). So it shows here that
    it runs, finds the model and the menu that it was built for, and has the program's kernel, and not when a unit is over. It answers 0, and 4 for what it cannot
    prove: where the first step of the second solve comes from, which it looks at after the menu."""
    for puzzle, good in (("jumble-off", (0,)), ("jumble-on", (0, 4))):
        solve = facts.built(program) / facts.build_product.fixture_session(puzzle)
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
            copy, expect, out = (Path(folder) / name for name in ("solve", "expect.json", "out.json"))
            shutil.copytree(solve, copy)
            known = private_record.solve((copy / "journal").read_bytes())
            expect.write_text(json.dumps({name: known[name] for name in ("last", "length", "frames", "genesis", "session")}
                                         | {name: found[name] for name in private_record.PINS}), encoding="utf-8")
            try:
                done = subprocess.run([str(judge), "replay", str(copy), "--expect", str(expect), "--out", str(out)], capture_output=True, text=True,
                                      encoding="utf-8", errors="replace", stdin=subprocess.DEVNULL, timeout=600)
                why = None if done.returncode in good else f"{done.stderr.strip()[:300]} ({done.returncode})"
            except (OSError, subprocess.SubprocessError) as error:
                why = fault(error)
        if why:
            raise Stop("fixture", f"the judge cannot read a solve of this program, {puzzle}: {why}")


def judged(unit: Path, task: str, judge: str, start: Path, table: dict | None) -> tuple[int, dict | None]:
    """How the judge ended, and its answer. The statement is read with `table`, or with the unit's own `wanted.json`."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        pictures, out, want = (Path(folder) / name for name in ("handoff.json", "out.json", "wanted.json"))
        if table is not None:
            want.write_text(json.dumps(table), encoding="utf-8")
        own = ["--table", str(want)] if table is not None else []
        given = ["--handoff", str(pictures)] if handoff.main([str(unit), "--out", str(pictures), *own]) == 0 else []
        done = subprocess.run([judge, "unit", str(unit), "--start", str(start / f"{task}.json"), "--out", str(out), *given],
                              capture_output=True, text=True, encoding="utf-8", errors="replace")
        return done.returncode, json.loads(out.read_text(encoding="utf-8")) if out.is_file() else None


def verdict(unit: Path, task: str, judge: str, start: Path | None) -> tuple[bool, str]:
    """Whether the unit passed, and the verdict in one line."""
    start = start or Path(json.loads((unit / "unit.json").read_text(encoding="utf-8"))["start"])
    code, said = judged(unit, task, judge, start, first := wanted(task))
    if first is None and (table := wanted(task, said)) is not None:
        code, said = judged(unit, task, judge, start, table)
    if said is None:
        return False, f"no verdict - the judge ended with {code}"
    why, wrong = "; ".join(said["reasons"] or said["missing"]), said["verdict"]
    if wrong in said["lines"]:  # an unprovable verdict has no failed line, and names its first open one
        at = said["lines"].index(wrong)
        with open(unit / "evidence" / "log-1.jsonl", "rb") as log:  # its first row says which words the unit was played with
            run = "run2" if json.loads(log.readline()).get("pins", {}).get("tasks") == 2 else "run1"
        sentences = next(one for one in check.of_run(check.load(HERE / "tasks.json"), run)["tasks"] if one["id"] == task)["passed"]
        why = f'line {at + 1}, "{sentences[at]}": {why}'
    passed = wrong == "Passed"
    return passed, f"{wrong} (channel {said['channel'] or 'not known'})" + ("" if passed else f" - {why}")


def heading(report: Path, task: str) -> re.Match | None:
    """The heading of the task in the report. A walk of rehearse.json from the task's start has another one, and is not the task."""
    return re.search(rf"(?m)^## {re.escape(task)} \(.*\n", report.read_text(encoding="utf-8"))


def put(report: Path, task: str, line: str) -> None:
    """Puts the line under the task's heading, in the place of an older one."""
    found = heading(report, task)
    text = found.string
    rest = re.sub(rf"\A{re.escape(MARK)}.*\n", "", text[found.end():])
    report.write_text(f"{text[:found.end()]}{MARK}{line}\n{rest}", encoding="utf-8", newline="\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Judge the units that rehearse.py played.")
    parser.add_argument("played", nargs="+", type=Path)
    parser.add_argument("--judge", required=True)
    parser.add_argument("--start", type=Path, default=None)
    args = parser.parse_args(argv)
    found = {report.resolve() for played in args.played for report in (played / "report.md", *played.glob("*/report.md"), *played.glob("*/*/report.md"))
             if report.is_file()}
    units = [(report, task, unit) for report in sorted(found) for task in JUDGED
             if (unit := report.parent / task / "unit").joinpath("evidence", "log-1.jsonl").is_file() and heading(report, task)]
    if not units:
        print("judge_runs: no played unit of a task with a judge", file=sys.stderr)
        return 2
    whole = True
    for report, task, unit in units:
        passed, line = verdict(unit, task, args.judge, args.start and args.start.resolve())
        put(report, task, line)
        whole &= passed
        print(f"{'/'.join(report.parent.parts[-2:])} {task}: {line}")
    return 0 if whole else 1


if __name__ == "__main__":
    raise SystemExit(main())
