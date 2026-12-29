"""Plays one short unscored hands-on for an outside reader of K2's runs (packet.md, section 13).

    python -B renderer/shell/k2_reference/handson.py SCRIPT.json PROGRAM OUT --start FOLDER [--private FILE]
    python -B renderer/shell/k2_reference/handson.py --check SCRIPT.json [--private FILE]

PROGRAM is a folder of program.py, FOLDER the start states of fixtures.py. The script plays through the real driver, window, surroundings and
private record on the channel `script`, as rehearse.py plays a reference: without a model, a key or the ledger. Its unit, with the
session and all evidence, lies in OUT-run, beside OUT and never in it. OUT itself is what a reader gets, and it is there only if every step went
through: step-01.png ... as the driver took them, and sheet.md.

A step of a script says what is sent (`say`, `actions`: at most eight of tools.json), what the picture has to show (`see`), and what the
program's own record has to hold: in `host` every command that the program takes, in its order and with its outcome, or none if the window
keeps the step to itself, and in `changes` whether the puzzle's state is another one afterwards. If the record says otherwise, or holds a
command that the script does not name, the run ends there and no reader's folder is made. Whether a picture
shows what `see` says, no code can tell: a person looks at every one before a reader gets the folder. Standard library only.
"""
from __future__ import annotations

import argparse
import contextlib
import json
import re
import shutil
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import beside  # noqa: E402
import check  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fixtures  # noqa: E402
import play  # noqa: E402
import record  # noqa: E402
import rehearse  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import unit as unit_mod  # noqa: E402
from driver import Stop  # noqa: E402

FORMAT, MAX_STEPS, MAX_MINUTES, MAX_QUESTIONS = "m600-handson/3", 30, 5, 6
FIELDS = {"format": str, "name": str, "minutes": int, "start": str, "steps": list, "questions": list}
STEP = {"say", "actions", "see", "host", "changes"}
OUTCOMES = ("done", "refused", "cancelled")
ACT = driver.TOOLS["act"]["input_schema"]
SPARE = 2  # looks beside the steps: one more at work that goes on beside the window, and the end
PATH = re.compile(r"(?i)(?:\b[a-z]:[\\/](?!/)|[\\/](?:users|home)[\\/]|\\\\)")
HIDDEN = re.compile(r"(?i)\b(?:" + "|".join(map(re.escape, fixtures.EJ_HIDDEN)) + r")\b")


def told(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip()) and value.isprintable()


def names_solution(text: str, start: Path | None = None) -> list[str]:
    """What `text` tells of the benchmark: an operand that a reference chose, one that a brief names, or a hidden task of EJ. The pieces and
    places that only a start state knows are looked for if its folder is given."""
    scripts, found = check.load_all()[1], []
    for script in scripts:
        state = check.load(start / f"{script['task']}.json") if start and (start / f"{script['task']}.json").is_file() else {}
        found += [f"names a solution ({hit})" for hit in check.leaks(script, text)]
        found += [f"names a piece or place of {script['task']} ({name})" for name, written in state.get("names", {}).items()
                  if re.search(rf"(?<![\w.]){re.escape(written.lstrip('@'))}(?!\w|\.\w)", text)]
    found += ["names a target of the benchmark"] if any(re.search(form, text) for form in check.public_forms(scripts)) else []
    return found + (["names a hidden task of EJ"] if HIDDEN.search(text) else [])


def leaves(actions: list[dict]) -> bool:
    """Whether Alt+F4 stands in the list: it closes the program, which driver.refusal allows."""
    held: set[str] = set()
    for action in actions:
        if {"Alt", "F4"} <= {action.get("key"), *held, *action.get("with", ())}:
            return True
        held = held | {action["key"]} if action["do"] == "hold" else held - {action.get("key")} if action["do"] == "release" else held
    return False


def check_step(number: int, step: object) -> list[str]:
    if not isinstance(step, dict) or set(step) != STEP:
        return [f"step {number}: it has to hold {', '.join(sorted(STEP))} and nothing else"]
    found = [f"{name} is no line of text" for name in ("say", "see") if not told(step[name])]
    why = driver.misfit({"actions": step["actions"]}, ACT, ACT["$defs"], "it") or driver.refusal(step["actions"], driver.ACTIONS) \
        or ("it leaves the program" if leaves(step["actions"]) else None)
    host = step["host"]
    if not isinstance(host, list) or not all(isinstance(one, dict) and set(one) == {"row", "outcome"} and told(one["row"]) and
                                             one["outcome"] in OUTCOMES for one in host):
        host = []
        found.append(f"host is a list of rows, each with one of {', '.join(OUTCOMES)}")
    if type(step["changes"]) is not bool or step["changes"] and not any(one["outcome"] == "done" for one in host):
        found.append("changes is true or false, and nothing changes without a row that is done")
    return [f"step {number}: {one}" for one in [*found, *filter(None, [why])]]


def check_script(data: object, *, private: Path | None = None, start: Path | None = None) -> list[str]:
    """Everything for which this script is not played."""
    if not isinstance(data, dict) or {name: type(value) for name, value in data.items()} != FIELDS:
        return [f"a script holds {', '.join(FIELDS)} and nothing else"]
    steps, questions = data["steps"], data["questions"]
    found = [f"format is not {FORMAT}"] if data["format"] != FORMAT else []
    found += ["name is no word"] if not re.fullmatch(r"[a-z]+", data["name"]) else []
    found += [f"minutes are not 1 to {MAX_MINUTES}"] if not 1 <= data["minutes"] <= MAX_MINUTES else []
    found += ["start is no task with a start state"] if data["start"] not in check.load(HERE / "tasks.json")["order"] else []
    found += [f"there are not 1 to {MAX_STEPS} steps"] if not 1 <= len(steps) <= MAX_STEPS else []
    found += [f"there are not 1 to {MAX_QUESTIONS} questions in words"] if not 1 <= len(questions) <= MAX_QUESTIONS or not all(map(told, questions)) else []
    wrong = [one for number, step in enumerate(steps, 1) for one in check_step(number, step)]
    if not wrong and sum(action["ms"] for step in steps for action in step["actions"] if action["do"] == "wait") >= data["minutes"] * 60_000:
        wrong.append("the waits alone use up its minutes")
    text = json.dumps(data, ensure_ascii=False)
    # The folder of the shipped scripts is read along: whatever stands there goes to a reader too.
    secrets = surroundings.Search(surroundings.private(private), HERE / "handson", {"the script": text}).first
    return found + wrong + secrets + names_solution(text, start) + (["it names a folder of a computer"] if PATH.search(text.replace("\\\\", "\\")) else [])


def sheet(script: dict, whys: list[str]) -> str:
    """The reader's sheet. It says of a step what was sent and what the record holds, and never that the picture shows it."""
    out = [f"# Hands-on: {script['name']}", "", "A script played these steps in the program's real window; nobody's answer is scored. Each step says what was sent, what",
           "the picture has to show, and what the program itself wrote down of it. Judge by the picture. If a row of small pictures stands under a",
           "picture, it shows how the window got there.", ""]
    for number, (step, why) in enumerate(zip(script["steps"], whys, strict=True), 1):
        out += [f"## Step {number:02d}", "", f"- Sent: {step['say']}", f"- Should show: {step['see']}", f"- Written down: {why}", f"- Picture: step-{number:02d}.png", ""]
    out += ["## Questions", ""]
    return "\n".join([*out, *(line for number, one in enumerate(script["questions"], 1) for line in (f"{number}. {one}", "", "Answer:", ""))])


def commands(rows: list[dict]) -> list[tuple[str, list[dict]]]:
    """Every command that the host took in these rows, in its order: the digest of its name, and the rows that tell of it alone, with those of
    the work that it began beside the window. Work that no command here began stands for one without a name."""
    host = [row for row in rows if row["body"].get("from") == "host"]
    begun = [row["body"] for row in host if row["body"].get("kind") == "begin"]
    jobs, found = [one for one in begun if one.get("work") == "job"], []
    for one in (one for one in begun if one.get("work") == "dispatch"):
        own = {("dispatch", one["id"])}
        running = any(row["body"].get("fate") == "running" and row["body"].get("id") == one["id"] for row in host)
        if running and (job := next((job for job in jobs if job.get("command") == one.get("command")), None)):
            jobs.remove(job)
            own.add(("job", job["id"]))
        alone = [row for row in host if (row["body"].get("work", "dispatch"), row["body"].get("id")) in own]
        found.append((next((row["body"]["row"] for row in alone if row["body"].get("kind") == "dispatch"), ""), alone))
    return found + [("", []) for _ in jobs]


def named(digests: list[str], host: list[dict]) -> str:
    table = check.Table()
    known = {rehearse.sha(name): name for name in (*table.rows, *table.drafts, *(one["row"] for one in host))}
    return ", ".join(known.get(digest, "a command that the table does not hold") for digest in digests) or "nothing"


def written(step: dict, rows: list[dict], before: dict, after: dict, evidence: list[dict], table: dict) -> str:
    """What the program's record holds of a step, in words for the reader; a record that does not fit the step ends the run."""
    def judged(row: str | None, outcome: str, told: list[dict]) -> str:
        status, why = rehearse.verify_step("handson", {"id": "0", "command": row, "expect": {"outcome": outcome, "moves": 1}}, told, before, after,
                                           0, 0, {}, {}, table, evidence)
        if status == "failed" or row and status != "ok":
            raise Stop("fixture", f"{row}: {why}" if row else why)
        return f"{row} was {outcome}"

    judged(None, "done", [])  # every action of the step was done
    host, took = step["host"], commands(rows)
    if [digest for digest, _ in took] != [rehearse.sha(one["row"]) for one in host]:
        raise Stop("fixture", f"the program wrote down {named([digest for digest, _ in took], host)}; "
                              f"the script names {', '.join(one['row'] for one in host) or 'nothing'}")
    said = ", ".join([judged(one["row"], one["outcome"], alone) for one, (_, alone) in zip(host, took)]) or "nothing, so that only the picture tells"
    if (changed := after["last"] != before["last"]) != step["changes"]:
        raise Stop("fixture", f"the puzzle's state {'changed' if changed else 'did not change'}")
    return f"{said}; the puzzle's state {'changed' if changed else 'stayed as it was'}."


def steps_played(unit: driver.Unit, world: Path, script: dict, done: list[tuple[str, str, int]], clock, stream) -> None:
    """Plays every step as a decision of its own, and adds to `done` its picture, by its name in the evidence, what was written down of it, and
    how many rows the record had by then. A step is held against all that came since the step before it, so that nothing falls between
    two. It ends as every unit does, with a `finish` that raises."""
    table, number = rehearse.load_table(), 0

    def act(name: str, given: dict) -> None:
        nonlocal number
        number += 1
        unit.decide({"id": f"msg_{number}", "stop_reason": "tool_use", "content": [{"type": "tool_use", "id": f"step_{number}", "name": name, "input": given}]})
        if unit.serve(f"step_{number}")[1]:
            raise Stop("fixture", "the driver refused it")

    def seen() -> tuple[list[dict], dict, list[dict]]:
        return rehearse.read_stream_rows(unit.record), rehearse.journal_state(world), record.read(unit.evidence.folder)[0]

    unit.begin()
    rows, before, evidence = seen()
    for at, step in enumerate(script["steps"], 1):
        try:
            act("act", {"actions": step["actions"]})
            until, waited = clock.monotonic() + rehearse.WORK, False
            while beside.at_work(rehearse.read_stream_rows(unit.record)[len(rows):]):
                if clock.monotonic() >= until:
                    raise Stop("fixture", "the work beside the window does not end")
                clock.sleep(0.2)
                waited = True
            if waited:  # one more look: the picture shows its end
                act("act", {"actions": [{"do": "wait", "ms": 300}]})
            now, after, kept = seen()
            done.append((unit.frame, written(step, now[len(rows):], before, after, kept[len(evidence):], table), len(now)))
            rows, before, evidence = now, after, kept
        except Stop as stop:
            raise Stop(stop.reason, f"step {at:02d}: {stop.note}") from None
        stream(f"step {at:02d}: {done[-1][1]}")
    act("finish", {"statement": "the hands-on is over"})


def apart(out: Path, program: Path, start: Path) -> tuple[Path, Path]:
    """The reader's folder and the run's beside it: both new, and in no checkout, program, start state or solve."""
    out = out.resolve()
    work = out.with_name(f"{out.name}-run")
    if out.exists() or work.exists():
        raise Stop("fixture", "the reader's folder or that of its run is there already")
    if any(out.is_relative_to(one.resolve()) for one in (check.ROOT, program, start)) or any(
            (folder / name).exists() for folder in out.parents for name in ("journal", "log-1.jsonl", "unit.json", "ledger.jsonl")):
        raise Stop("fixture", "the reader's folder lies in a checkout, a program, a start state, a solve or evidence")
    return out, work


def run(script_path: Path, program: Path, out: Path, start: Path, *, private: Path | None = None, api=None, clock=time, window_factory=None,
        stream=print) -> Path:
    """Plays a whole script, and makes the reader's folder once all of it went through."""
    script = check.load(script_path)
    if found := check_script(script, private=private, start=start):
        raise Stop("fixture", "; ".join(found))
    steps = script["steps"]
    alone = spend.LEDGER.with_name("driver")  # one driver at a time plays on a machine (play.py)
    with spend.locked(alone, 0) if alone.parent.is_dir() else contextlib.nullcontext():
        out, work = apart(out, program, start)
        try:
            path = unit_mod.make(script["start"], program, work, start=start, private=private)
            # It ends in its own time, whatever the task whose start state it has allows.
            limits = {"decisions": 2 * len(steps) + SPARE, "actions": sum(len(step["actions"]) + 1 for step in steps) + SPARE, "minutes": script["minutes"]}
            path.write_text(json.dumps(check.load(path) | {"limits": limits}, indent=1) + "\n", encoding="utf-8", newline="\n")
            config, task, state = play.read(path)
            parts = play.Parts(path, config, task, state, api, clock)
            surroundings.prepare(parts.world, parts.start / parts.start_id, state, None if config["safe"] else parts.program / facts.OVERLAY)
            unit = parts.unit(check.solver_view(task), parts.world, parts.evidence("evidence", parts.world))
        except BaseException:
            shutil.rmtree(work, ignore_errors=True)  # this run made it, and nothing was played: the next one may have the name
            raise
        if window_factory:
            unit.window = window_factory(parts.world, clock)
            unit.window.record, unit.facts = unit.record, lambda: parts.known["shows"]
        done: list[tuple[str, str, int]] = []
        result = unit.played(lambda: steps_played(unit, parts.world, script, done, clock, stream))
    if result["reason"] != "finish":
        raise Stop(result["reason"], result["note"])
    if result["also"] or result.get("record") != "kept" or len(done) != len(steps):
        raise Stop("incomplete evidence", "; ".join(": ".join(one) for one in result["also"]) or "the private record was not kept")
    late = [digest for digest, _ in commands(rehearse.read_stream_rows(unit.record)[done[-1][2]:])]
    if (leaves := rehearse.sha("app.exit")) in late:  # that the program closes is no part of a step
        late = late[:late.index(leaves)]
    if late:
        raise Stop("fixture", f"after the last step the program wrote down {named(late, [])}")
    text = sheet(script, [why for _, why, _ in done])
    if found := parts.search.texts({"the sheet": text}) + names_solution(text, start) + (["it names a folder of a computer"] if PATH.search(text) else []):
        raise Stop("private text in reach", "; ".join(found))
    made = work / "reader"  # whole before it gets its place
    made.mkdir()
    for number, (frame, _, _) in enumerate(done, 1):
        shutil.copyfile(path.parent / "evidence" / "frames" / f"{frame}.png", made / f"step-{number:02d}.png")
    (made / "sheet.md").write_text(text, encoding="utf-8", newline="\n")
    made.rename(out)
    stream(f"{len(done)} pictures and sheet.md: look at each picture before a reader gets them")
    return out


def main(argv: list[str] | None = None, *, stream=print, **given) -> int:
    parser = argparse.ArgumentParser(description="Play a short unscored hands-on for an outside reader.")
    parser.add_argument("script", type=Path)
    parser.add_argument("program", type=Path, nargs="?", help="a folder of program.py")
    parser.add_argument("out", type=Path, nargs="?", help="the reader's folder, which is not there yet")
    parser.add_argument("--start", type=Path, help="the folder of fixtures.py")
    parser.add_argument("--private", type=Path, help="a list of further private texts, one a line")
    parser.add_argument("--check", action="store_true", help="only check the script")
    args = parser.parse_args(argv)
    try:
        if args.check:
            found = check_script(check.load(args.script), private=args.private, start=args.start)
            stream("\n".join(found) or "ok")
            return int(bool(found))
        if not (args.program and args.out and args.start):
            raise Stop("fixture", "it needs a program, a folder for the reader and the start states")
        run(args.script, args.program, args.out, args.start, private=args.private, stream=stream, **given)
    except (Exception, KeyboardInterrupt) as error:  # in our own words: what an exception says itself may name a folder
        stream(f"handson: {'interrupted' if isinstance(error, KeyboardInterrupt) else driver.fault(error)}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
