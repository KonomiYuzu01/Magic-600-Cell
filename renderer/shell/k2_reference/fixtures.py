"""The start states of K2's solver-agent benchmark (packet.md, section 8): a session folder for each task, and beside it, never
in it, a private record.

    python -B renderer/shell/k2_reference/fixtures.py OUT [--binary EXE] [--task M3]... [--log FILE]
    python -B renderer/shell/k2_reference/fixtures.py OUT --ej [--binary EXE] [--log FILE]

`c600-k2-fixtures` (renderer/bridge/host/src/bin) makes the sessions in OUT, from legal turns through the command layer, and
resumes a copy of each through the host. OUT is a new or an empty folder outside the checkout, since all of it is build output.
For a task that was made it holds then:

- `M3/session/`: the solve that the program resumes. A unit gets a copy of its own; a resume writes into the folder.
- `M6/practice/fixture.json`, for M6 alone: the start of the practice copy, as `session.practice` takes it; the record names
  it `practice_fixture`. The opening is an entry of the copy, so its prepared entries are read from it once it is open.
- `M2/session/` holds a script that was never saved, where the program keeps one; the window's first layout has the history.
- `M9/files/`, for M9 alone: every file that the research session is granted, at the path that is its name in the program's list.
  The session itself is not there: the program makes a new, empty one beside `M9/session`, and the files are granted to it then.
- `M10/files/`, for M10 alone: the two logs. The folder is granted to the solve, and in the program's list each name begins with
  the folder's, as in `files/log-1.c600log`. The preferences and the unsaved script are in `M10/session`, where the program keeps them.
- `M11/session/` has one step of the layout history, which leaves the window at the density preset Default. The shipped preset is
  the densest one, and the window reads no density from a solve's preferences.
- `M3.json`: the record, which no solver sees. `named` (the text of each name in the brief) and `history` (the number of prepared
  entries of the move history) are what the driver puts into the prompt. `files_digest` is `digest` of the folder `M3`,
  `state_digest` the head's. `prepared` lists every action before the solver's own, of each history and of none, with its order and the state after it, and with its
  `event`, the journal's name for it, where it made a new state. `operands` holds the values that the reference script waits for, and
  `locks`, `library` and `documents` what else the start state holds; a document is a file of `files/`, with its digest.

`--ej` makes the twelve start states of the Jumbling expert unit instead and reads the heights of each again. The screen
names the three visible ones; the hidden ones are only counted there. Their folders and records stand in OUT under their
names, and `--log` writes a line for each of the twelve: keep both from the solver.

The same input gives the same bytes. A task whose start state needs something that main does not have yet gets neither folder
nor record; its line names the package that brings it. Exit 0 only if every task was made.

Standard library only.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402

FORMAT = "m600-k2-fixture/1"
# What a line of the generator says of a start state that it made.
MADE = {"task", "session", "puzzle", "state_digest", "history", "prepared", "locks", "library", "documents", "operands",
        "names"}
ES_TASK = "ES"
EJ_WORDS = HERE / "ej_words.json"
EJ_TASKS = (
    "EJ4", "EJ4-h1", "EJ4-h2", "EJ4-h3",
    "EJ6", "EJ6-h1", "EJ6-h2", "EJ6-h3",
    "EJ8", "EJ8-h1", "EJ8-h2", "EJ8-h3",
)
EJ_VISIBLE = ("EJ4", "EJ6", "EJ8")
EJ_HIDDEN = tuple(name for name in EJ_TASKS if "-h" in name)
MADE_EJ = MADE | {"off", "heights"}
BRIDGE = check.ROOT / "renderer" / "bridge"
BINARY = BRIDGE / "target" / "release" / ("c600-k2-fixtures" + (".exe" if sys.platform == "win32" else ""))
# M11's control: it stands in the first context of every layout, has a help text of its own, and pressing it changes nothing,
# since that start state has no lock.
CONTROL = "protection.orbit.unlock"
FILE_TIME = 1_798_000_000  # any fixed moment


def label(name: str) -> str:
    """The name of a task in a text that can reach a screen: a hidden one is not named."""
    return "a hidden EJ task" if name in EJ_HIDDEN else name


def digest(folder: Path) -> str:
    """The digest of all files of a folder, by name and content."""
    files = {path.relative_to(folder).as_posix(): path for path in folder.rglob("*") if path.is_file()}
    rows = [[name, hashlib.sha256(files[name].read_bytes()).hexdigest()] for name in sorted(files)]
    return hashlib.sha256(json.dumps(rows, separators=(",", ":")).encode("utf-8")).hexdigest()


def on_screen(ty: str, value: object, written: str | None = None) -> str:
    """The text under which the program shows an operand and reads it back. `written` is the generator's name of a piece or a place
    (`O30.C3.bad`, `@O30.C3.bad`): its number is no name in the program."""
    if ty in ("PieceId", "PositionId"):
        if not written or not re.fullmatch(rf"{'' if ty == 'PieceId' else '@'}O\d\d\.C\d+(\.[a-d]+)?", written):
            raise ValueError(f"the generator gives no name of a {ty}: {written!r}")
        return written
    if ty == "TermOrCommandId":
        rows = {row["id"]: row["label"] for row in check.load(check.TABLE)["commands"]}
        return check.load(check.DESIGN / "command-labels.json")["labels"].get(value, rows[value])
    return " and ".join(value) if ty == "List<Text>" else str(value)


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


def names(task: dict, script: dict, written: dict[str, str]) -> dict[str, str]:
    """The text for each name that the task gives to its solver. Several files under one name stand sorted: the script's own
    order would say which is which (M10's damaged log)."""
    several: dict[str, list[str]] = {}
    for name, spec in script["operands"].items():
        key = check.called(name, spec)
        if key in task.get("named", {}) and not name.endswith(".home"):  # a piece is named by its home
            several.setdefault(key, []).append(on_screen(spec["type"], spec["value"], written.get(name)))
            if spec["type"] == "FileRef":
                several[key].sort()
    named = {key: " and ".join(shown) for key, shown in several.items()}
    if set(named) != set(task.get("named", {})):
        raise ValueError(f"{task['id']}: the start state names {sorted(named)}")
    return named


def told(record: dict) -> str:
    """All that a solver is told of a start state."""
    return "\n".join([*(f"{name}: {value}" for name, value in record["named"].items()), f"{record['history']} actions"])


def leaks(script: dict, record: dict) -> list[str]:
    """What the visible part gives away: an operand that the reference chose, a word of the library, of the prepared actions or
    of the setup, or the chosen macro or a chosen file by its name. That name stands in the library or in the list of files
    beside the others, where it says nothing, and a file that the task names itself is no hint either."""
    script = complete(script, record["operands"])
    named = {name for spec in script["operands"].values() if spec["given_by"] == "fixture" and spec["type"] == "List<Text>"
             for name in spec["value"]}
    words = {f"word {n}": row["letters"] for n, row in enumerate(record["library"] + record["prepared"]) if "letters" in row}
    hidden, shown = {}, []
    for name, spec in script["operands"].items():
        if spec["type"] == "SetupRow":
            row = check.setup_row(spec["value"])
            words |= {"setup": row["setup"], "cleanup": row["setup"], "prepare": [-letter for letter in reversed(row["setup"])]}
            hidden["node"] = {"type": "Nat", "given_by": "script", "value": row["node"]}
        elif spec["type"] == "MacroRevisionRef" and spec["given_by"] == "script":
            shown.append((name, spec["value"].removeprefix("macro/")))
        elif spec["type"] == "Map<Text,Text>" and spec["given_by"] == "script":
            hidden[name] = spec | {"value": {}}
            shown += [(name, file) for file in spec["value"].values() if file not in named]
    hidden |= {name: {"type": "WordRef", "given_by": "script", "value": word} for name, word in words.items()}
    text = told(record)
    found = [*dict.fromkeys(f"{script['id']} {name}" for name, label in shown
                            if re.search(rf"(?i)(?<!\w){re.escape(label)}(?!\w)", text))]
    inventory = "\n".join(row["name"] for row in record["library"] + record["documents"])
    return found + check.leaks(script | {"operands": script["operands"] | hidden}, f"{text}\n{inventory}")


def record_of(made: dict, task: dict, script: dict, out: Path) -> dict:
    operands = made["operands"]
    # The files that a solver can choose from have one time: the later one of M10's logs would be the damaged one.
    for path in (out / task["id"] / "files").rglob("*"):
        if path.is_file():
            os.utime(path, (FILE_TIME, FILE_TIME))
    if task["id"] == "M11":
        operands = {"control": CONTROL, "earlier": made["prepared"][0]["event"]}
    record = {"format": FORMAT, **made, "operands": operands, "named": names(task, complete(script, operands), made["names"]),
              "files_digest": digest(out / task["id"])}
    practice = f"{task['id']}/practice/fixture.json"
    if (out / practice).is_file():
        record["practice_fixture"] = practice
    found = leaks(script, record)
    if found:
        raise ValueError(f"the visible part of {task['id']} gives away {found}")
    return record


def es_record_of(made: dict, out: Path) -> dict:
    if made["puzzle"] != "jumble-off" or made["locks"] or made["library"] or made["documents"] or made["operands"]:
        raise ValueError("ES: unexpected start state fields")
    # The scramble and the cleared draft are steps of the desk; its moves are those that the move history has.
    rows = check.Table().rows
    moves = [entry for entry in made["prepared"] if rows[entry["row"]]["undo"] == "journal"]
    if not moves or made["history"] != len(moves) or made["prepared"][-1]["post"] != made["state_digest"]:
        raise ValueError("ES: prepared history disagrees with state_digest")
    return {"format": FORMAT, **made, "named": {}, "files_digest": digest(out / ES_TASK)}


def ej_record_of(made: dict, out: Path) -> dict:
    name = made["task"]
    if not isinstance(made["off"], int) or isinstance(made["off"], bool) or made["off"] < 0:
        raise ValueError(f"{label(name)}: invalid off-lattice count")
    if not isinstance(made["heights"], dict) or not all(
        isinstance(key, str) and key.isdigit() and isinstance(val, int) and not isinstance(val, bool) and val >= 0
        for key, val in made["heights"].items()
    ):
        raise ValueError(f"{label(name)}: invalid heights")
    return {"format": FORMAT, **made, "named": {}, "files_digest": digest(out / name)}


def answers(text: str, wanted: list[str]) -> list[dict]:
    """The generator's lines, one for each wanted task in order: either a start state or what is missing for it."""
    rows = [json.loads(line) for line in text.splitlines()]
    if [row.get("task") if isinstance(row, dict) else None for row in rows] != wanted:
        raise ValueError(f"the generator does not answer once for each of {', '.join(map(label, wanted))}")
    for row in rows:
        expected = MADE_EJ if row["task"] in EJ_TASKS else MADE
        if set(row) != expected and (set(row) != {"task", "missing"} or not row["missing"]):
            raise ValueError(f"the generator's answer for {label(row['task'])} is neither a start state nor what is missing")
    return rows


def make(binary: Path, out: Path, wanted: tuple[str, ...] = ()) -> tuple[dict[str, dict], dict[str, list[dict]]]:
    """Makes the start states in `out`; answers the records, and for each other task what is missing."""
    tasks, scripts = check.load_all()
    command = [str(binary), "--assets", str(check.ROOT / "assets"), "--menu", str(check.MENU), "--out", str(out)]
    if any(task in EJ_TASKS for task in wanted):
        command += ["--words", str(EJ_WORDS)]
    command += [part for task in wanted for part in ("--task", task)]
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8")
    if done.returncode:
        raise ValueError(done.stderr.strip() or f"{binary.name} ended with {done.returncode}")
    rows = answers(done.stdout, list(wanted) or tasks["order"])
    by_id, by_task = {task["id"]: task for task in tasks["tasks"]}, {script["task"]: script for script in scripts}
    missing = {row["task"]: row["missing"] for row in rows if "missing" in row}
    records = {
        row["task"]: (
            ej_record_of(row, out)
            if row["task"] in EJ_TASKS
            else es_record_of(row, out)
            if row["task"] == ES_TASK
            else record_of(row, by_id[row["task"]], by_task[row["task"]], out)
        )
        for row in rows
        if "missing" not in row
    }
    for name, record in records.items():
        body = json.dumps(record, ensure_ascii=False, indent=1, sort_keys=True) + "\n"
        (out / f"{name}.json").write_text(body, encoding="utf-8", newline="\n")
    return records, missing


def replay_ej(binary: Path, words: Path = EJ_WORDS, *, timeout: float | None = None) -> dict:
    """Replays all twelve canonical EJ words in the exact engine without creating sessions."""
    command = [str(binary), "replay", "--assets", str(check.ROOT / "assets"), "--menu", str(check.MENU), "--words", str(words)]
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", timeout=timeout)
    if done.returncode:
        raise ValueError(done.stderr.strip() or f"{binary.name} replay ended with {done.returncode}")
    lines = [line for line in done.stdout.splitlines() if line.strip()]
    if len(lines) != 1:
        raise ValueError(f"{binary.name} replay returned {len(lines)} lines")
    return json.loads(lines[0])


def check_heights(binary: Path, session: Path, *, timeout: float | None = None) -> dict:
    """Checks one session through `c600-k2-fixtures heights` (full lifecycle resume + left heights)."""
    command = [str(binary), "heights", "--assets", str(check.ROOT / "assets"), "--menu", str(check.MENU), "--session", str(session)]
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", timeout=timeout)
    if done.returncode:
        raise ValueError(done.stderr.strip() or f"{binary.name} heights ended with {done.returncode}")
    lines = [line for line in done.stdout.splitlines() if line.strip()]
    if len(lines) != 1:
        raise ValueError(f"{binary.name} heights returned {len(lines)} lines")
    return json.loads(lines[0])


def verify_ej(binary: Path, out: Path, records: dict[str, dict], *, timeout: float | None = None) -> None:
    """Verifies every made EJ session in `out` with `heights` and confirms source files are unchanged."""
    for name, record in records.items():
        if name not in EJ_TASKS:
            continue
        folder = out / name
        before = digest(folder)
        if before != record["files_digest"]:
            raise ValueError(f"{label(name)}: files_digest mismatch before heights check")
        replayed = check_heights(binary, out / record["session"], timeout=timeout)
        if (replayed.get("state_digest"), replayed.get("off"), replayed.get("heights")) != (
            record["state_digest"], record["off"], record["heights"]
        ):
            raise ValueError("EJ heights check disagreed with made record")
        if digest(folder) != before:
            raise ValueError("EJ heights check modified the session folder")


def main() -> int:
    parser = argparse.ArgumentParser(description="Makes the start states of K2's solver-agent benchmark.")
    parser.add_argument("out", type=Path, help="a new or an empty folder outside the checkout")
    parser.add_argument("--binary", type=Path, default=BINARY, help="the built c600-k2-fixtures")
    parser.add_argument("--task", action="append", default=[], help="one task; every one without it")
    parser.add_argument("--ej", action="store_true", help="make and heights-check all twelve EJ start states")
    parser.add_argument("--log", type=Path, default=None, help="private log file for per-task records (required to log hidden tasks)")
    args = parser.parse_args()
    if args.ej and args.task:
        parser.error("--ej cannot be combined with --task")
    out = args.out.resolve()
    if out.is_relative_to(check.ROOT):
        parser.error("the output folder is inside the checkout")
    wanted = EJ_TASKS if args.ej else tuple(args.task)
    try:
        records, missing = make(args.binary, out, wanted)
        if args.ej:
            verify_ej(args.binary, out, records)
    except (OSError, ValueError) as error:
        print(f"fixtures: {error}", file=sys.stderr)
        return 1
    private_lines: list[str] = []
    hidden_count = 0
    for name, record in records.items():
        line = f"{name}: made, {record['history']} prepared actions, state {record['state_digest']}"
        private_lines.append(line)
        if name in EJ_HIDDEN:
            hidden_count += 1
        else:
            print(line)
    if hidden_count:
        print(f"hidden EJ tasks: {hidden_count} made")
    if args.log is not None:
        args.log.parent.mkdir(parents=True, exist_ok=True)
        args.log.write_text("\n".join(private_lines) + ("\n" if private_lines else ""), encoding="utf-8", newline="\n")
    for name, needs in missing.items():
        print(f"{name}: refused, waits for " + ", ".join(f"{row['package']} ({row['needs']})" for row in needs))
    return 1 if missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
