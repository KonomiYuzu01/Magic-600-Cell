"""The start states of K2's solver-agent benchmark (packet.md, section 8): a session folder for each task, and beside it, never
in it, a private record.

    python -B renderer/shell/k2_reference/fixtures.py OUT [--binary EXE] [--task M3]...

`c600-k2-fixtures` (renderer/bridge/host/src/bin) makes the sessions in OUT, from legal turns through the command layer, and
resumes a copy of each through the host. OUT is a new or an empty folder outside the checkout, since all of it is build output.
For a task that was made it holds then:

- `M3/session/`: the solve that the program resumes. A unit gets a copy of its own; a resume writes into the folder.
- `M3/practice/fixture.json`, for M6 alone: the start of the practice copy, as `session.practice` takes it.
- `M3.json`: the record, which no solver sees. `named` (the text of each name in the brief) and `history` (the number of
  prepared actions) are what the driver puts into the prompt. `files_digest` is `digest` of the folder `M3`, `state_digest` the
  head's. `prepared` lists every entry of the move history with the state after it, `operands` the values that the reference
  script waits for, and `locks`, `library` and `documents` what else the session holds.

The same input gives the same bytes. A task whose start state needs something that main does not have yet gets neither folder
nor record; its line names the package that brings it. Exit 0 only if every task was made.

Standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402

FORMAT = "m600-k2-fixture/1"
BRIDGE = check.ROOT / "renderer" / "bridge"
BINARY = BRIDGE / "target" / "release" / ("c600-k2-fixtures" + (".exe" if sys.platform == "win32" else ""))
# M11's control: it stands in the first context of every layout, has a help text of its own, and pressing it changes nothing,
# since that start state has no lock.
CONTROL = "protection.orbit.unlock"


def digest(folder: Path) -> str:
    """The digest of all files of a folder, by name and content."""
    files = {path.relative_to(folder).as_posix(): path for path in folder.rglob("*") if path.is_file()}
    rows = [[name, hashlib.sha256(files[name].read_bytes()).hexdigest()] for name in sorted(files)]
    return hashlib.sha256(json.dumps(rows, separators=(",", ":")).encode("utf-8")).hexdigest()


def on_screen(ty: str, value: object) -> str:
    """The text under which the program shows an operand (`OrbitAtlas` in tools/looklab/app/Chrome/Model/Solving.cs)."""
    if ty in ("PieceId", "PositionId"):
        return f"{'pc' if ty == 'PieceId' else 'p'}{value:04}"
    if ty == "TermOrCommandId":
        rows = {row["id"]: row["label"] for row in check.load(check.TABLE)["commands"]}
        return check.load(check.DESIGN / "command-labels.json")["labels"].get(value, rows[value])
    return str(value)


def complete(script: dict, operands: dict) -> dict:
    """`script` with the operands that it waits for."""
    waiting = {name for name, spec in script["operands"].items() if spec["value"] is None}
    if set(operands) != waiting:
        raise ValueError(f"{script['id']} waits for {sorted(waiting)}, and the start state gives {sorted(operands)}")
    for name, value in operands.items():
        if not check.form(script["operands"][name]["type"], value):
            raise ValueError(f"{script['id']} {name}: {value!r} is no {script['operands'][name]['type']}")
    return script | {"operands": {name: spec | {"value": operands.get(name, spec["value"])}
                                  for name, spec in script["operands"].items()}}


def names(task: dict, script: dict) -> dict[str, str]:
    """The text for each name that the task gives to its solver."""
    named: dict[str, str] = {}
    for name, spec in script["operands"].items():
        key = check.called(name, spec)
        if key in task.get("named", {}) and not name.endswith(".home"):  # a piece is named by its home
            shown = on_screen(spec["type"], spec["value"])
            named[key] = f"{named[key]} and {shown}" if key in named else shown
    if set(named) != set(task.get("named", {})):
        raise ValueError(f"{task['id']}: the start state names {sorted(named)}")
    return named


def visible(record: dict) -> str:
    """All that a solver is told of a start state, and the names that it finds in the program."""
    lines = [f"{name}: {value}" for name, value in record["named"].items()]
    return "\n".join([*lines, f"{record['history']} actions", *(row["name"] for row in record["library"] + record["documents"])])


def leaks(script: dict, record: dict) -> list[str]:
    """What the visible part gives away: an operand that the reference chose, or a word of the library, of the prepared actions
    or of the setup."""
    script = complete(script, record["operands"])
    words = [row["letters"] for row in record["library"] + record["prepared"] if "letters" in row]
    words += [json.loads(spec["value"])["setup"] for spec in script["operands"].values() if spec["type"] == "SetupRow"]
    hidden = {f"word {n}": {"type": "WordRef", "given_by": "script", "value": word} for n, word in enumerate(words)}
    return check.leaks(script | {"operands": script["operands"] | hidden}, visible(record))


def record_of(made: dict, task: dict, script: dict, out: Path) -> dict:
    operands = made["operands"]
    if task["id"] == "M11":
        operands = {"control": CONTROL, "earlier": made["prepared"][0]["post"]}
    record = {"format": FORMAT, **made, "operands": operands, "named": names(task, complete(script, operands)),
              "files_digest": digest(out / task["id"])}
    found = leaks(script, record)
    if found:
        raise ValueError(f"the visible part of {task['id']} gives away {found}")
    return record


def make(binary: Path, out: Path, wanted: tuple[str, ...] = ()) -> tuple[dict[str, dict], dict[str, list[dict]]]:
    """Makes the start states in `out`; answers the records, and for each other task what is missing."""
    tasks, scripts = check.load_all()
    command = [str(binary), "--assets", str(check.ROOT / "assets"), "--menu", str(check.MENU), "--out", str(out)]
    command += [part for task in wanted for part in ("--task", task)]
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8")
    if done.returncode:
        raise ValueError(done.stderr.strip() or f"{binary.name} ended with {done.returncode}")
    by_task = {script["task"]: script for script in scripts}
    records, missing = {}, {}
    for made in map(json.loads, done.stdout.splitlines()):
        name = made["task"]
        if "missing" in made:
            missing[name] = made["missing"]
            continue
        task = next(task for task in tasks["tasks"] if task["id"] == name)
        records[name] = record_of(made, task, by_task[name], out)
        body = json.dumps(records[name], ensure_ascii=False, indent=1, sort_keys=True) + "\n"
        (out / f"{name}.json").write_text(body, encoding="utf-8", newline="\n")
    return records, missing


def main() -> int:
    parser = argparse.ArgumentParser(description="Makes the start states of K2's solver-agent benchmark.")
    parser.add_argument("out", type=Path, help="a new or an empty folder outside the checkout")
    parser.add_argument("--binary", type=Path, default=BINARY, help="the built c600-k2-fixtures")
    parser.add_argument("--task", action="append", default=[], help="one task; every one without it")
    args = parser.parse_args()
    out = args.out.resolve()
    if out.is_relative_to(check.ROOT):
        parser.error("the output folder is inside the checkout")
    try:
        records, missing = make(args.binary, out, tuple(args.task))
    except (OSError, ValueError) as error:
        print(f"fixtures: {error}", file=sys.stderr)
        return 1
    for name, record in records.items():
        print(f"{name}: made, {record['history']} prepared actions, state {record['state_digest']}")
    for name, needs in missing.items():
        print(f"{name}: refused, waits for " + ", ".join(f"{row['package']} ({row['needs']})" for row in needs))
    return 1 if missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
