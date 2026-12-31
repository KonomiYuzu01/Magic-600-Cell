"""How many calls of Codex a formal run may still make (owner, 27 December 2026: 1,400 credits for run 1, and 5,600 for run 2). No record of a
call says what it cost in credits. So this counts calls: a person looks at the balance, writes it down once for each run with the number of
calls that its share allows, and looks at the balance again after the run. Nothing here reads an account.

    python -B renderer/shell/k2_reference/calls.py begin RUN CALLS CREDITS    once for each run: how many calls it may make, and the balance
    python -B renderer/shell/k2_reference/calls.py after RUN CREDITS          the balance after the run's last call
    python -B renderer/shell/k2_reference/calls.py status RUN
    python -B renderer/shell/k2_reference/calls.py call UNIT ARGUMENTS  counts one call and then starts it, by tools/agents/codex_review.py
                                                                        with these arguments

A call is on the disk before it starts, and nothing takes it back: a process that dies at any point leaves one too many counted, and never
one too few. So does a call that Codex or its wrapper refused. Each run has a file of its own beside the ledger of spend.py, whose lines
hold the digest of the line before; the number of its lines and the digest of the last one stand in the ledger, as those of a unit's evidence do.
A file that is gone, cut off or changed allows no call. There is no way to raise a number or to write a second balance before a run: that is a
person's decision, and a new file. Each balance stands there with its time. One after which a call was made is not that after the run any more.

Exit 2 if no call was started, else that of the call. Standard library only.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import spend  # noqa: E402
from driver import Stop, fault  # noqa: E402
from record import sha  # noqa: E402

FORMAT, MOST = "m600-k2-codex-calls/1", 10_000
WRAPPER = check.ROOT / "tools" / "agents" / "codex_review.py"


def read(run: str) -> tuple[Path, list[bytes]]:
    """The run's file and its lines, if they are all there. A last line that no mark knows yet is one whose process died: it counts."""
    if run not in spend.FORMAL:
        raise Stop("budget refused", "only a formal run has calls of Codex")
    path = spend.LEDGER.with_name("codex") / f"{run}.jsonl"
    marked, head = spend.Ledger().marked(f"{run}.codex")
    data = path.read_bytes() if path.exists() else b""
    lines = data.splitlines(True)
    try:
        rows = [json.loads(line) for line in lines]
        whole = all(line.endswith(b"\n") for line in lines) and len(lines) - marked in (0, 1) and (not marked or sha(lines[marked - 1]) == head) \
            and all(row["before"] == (sha(lines[n - 1]) if n else "") and row["n"] == n for n, row in enumerate(rows)) \
            and (not rows or (rows[0]["format"], rows[0]["run"], type(rows[0]["calls"])) == (FORMAT, run, int))
    except (ValueError, KeyError, TypeError):
        whole = False
    if not whole:
        raise Stop("damaged evidence", f"the calls of {run} are not as they were written down")
    if len(lines) > marked:
        mark(run, lines)
    return path, lines


def add(run: str, path: Path, lines: list[bytes], fields: dict) -> None:
    line = json.dumps({"n": len(lines), "before": sha(lines[-1]) if lines else "", "at": round(time.time(), 3)} | fields, separators=(",", ":")).encode() + b"\n"
    path.parent.mkdir(exist_ok=True)
    with open(path, "ab") as file:
        file.write(line)
        file.flush()
        os.fsync(file.fileno())
    mark(run, [*lines, line])


def mark(run: str, lines: list[bytes]) -> None:
    folder = spend.LEDGER.with_name("units")
    folder.mkdir(exist_ok=True)
    spend.replaced(folder / f"{run}.codex.json", {"rows": len(lines), "head": sha(lines[-1])})
    spend.Ledger().carry()


def balance(credits: object) -> float:
    """The credits that a person read, if they are a number."""
    if isinstance(credits, str) and re.fullmatch(r"\d+(\.\d+)?", credits):
        credits = float(credits) if "." in credits else int(credits)
    if type(credits) not in (int, float) or not 0 <= credits < 10**9:
        raise Stop("budget refused", "the balance is no number of credits, as in 5600 or 5600.5")
    return credits


def begin(run: str, calls: int, credits: float) -> None:
    """Writes down once how many calls this run may make, and the balance before it."""
    if type(calls) is not int or not 0 < calls <= MOST:
        raise Stop("budget refused", f"a run has one to {MOST} calls")
    credits = balance(credits)
    with spend.locked(spend.LEDGER.with_name("codex")):
        path, lines = read(run)
        if lines:
            raise Stop("budget refused", f"the number of {run}'s calls is written down already")
        add(run, path, lines, {"format": FORMAT, "run": run, "calls": calls, "credits": credits})


def after(run: str, credits: float) -> None:
    """Writes down the balance after the run, or once more if a call was made since."""
    credits = balance(credits)
    with spend.locked(spend.LEDGER.with_name("codex")):
        path, lines = read(run)
        if not lines:
            raise Stop("budget refused", f"nobody has said how many calls {run} may make")
        if lines[1:] and "credits" in json.loads(lines[-1]):
            raise Stop("budget refused", f"the balance after {run} is written down already, and no call was made since")
        add(run, path, lines, {"credits": credits})


def made(lines: list[bytes]) -> int:
    """How many of the lines behind the first one are calls: all but those with a balance."""
    return sum("credits" not in json.loads(line) for line in lines[1:])


def taken(run: str) -> tuple[int, int]:
    """How many calls this run has made, and how many it may make."""
    with spend.locked(spend.LEDGER.with_name("codex")):
        _, lines = read(run)
    return (made(lines), json.loads(lines[0])["calls"]) if lines else (0, 0)


def balances(run: str) -> list[str]:
    """What is written down of the balance before and after this run, each with its time."""
    with spend.locked(spend.LEDGER.with_name("codex")):
        rows = [json.loads(line) for line in read(run)[1]]

    def said(row: dict) -> str:
        return f"{row['credits']} credits, {time.strftime('%Y-%m-%d %H:%M', time.gmtime(row['at']))} UTC" if "credits" in row else "not written down"
    if not rows:
        return []
    late = any("credits" in row for row in rows[1:]) and "credits" not in rows[-1]
    return [f"before the run: {said(rows[0])}", f"after the run: {said(rows[-1] if rows[1:] else {})}{' since the last call' * late}"]


def take(unit: str) -> int:
    """Counts one more call for this unit, before it starts, and answers its number in the run."""
    if not spend.UNIT.fullmatch(unit):
        raise Stop("budget refused", "this is no name of a unit")
    run = unit.partition("/")[0]
    with spend.locked(spend.LEDGER.with_name("codex")):
        path, lines = read(run)
        if not lines:
            raise Stop("budget refused", f"nobody has said how many calls {run} may make")
        if (before := made(lines)) >= (most := json.loads(lines[0])["calls"]):
            raise Stop("budget refused", f"{before} of {most} calls of {run} are made")
        add(run, path, lines, {"unit": unit})
    return before + 1


def main(argv: list[str]) -> int:
    try:
        if argv[0] == "begin":
            begin(argv[1], int(argv[2]), argv[3] if argv[3:] else None)
        elif argv[0] == "after":
            after(argv[1], argv[2])
        elif argv[0] == "call":
            take(argv[1])
            return subprocess.run([sys.executable, str(WRAPPER), *argv[2:]]).returncode
        elif argv[0] != "status":
            raise Stop("budget refused", "begin, after, status or call")
        print("\n".join(["{} of {} calls are made".format(*taken(argv[1])), *balances(argv[1])]))
        return 0
    except Exception as error:
        print(fault(error))
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
