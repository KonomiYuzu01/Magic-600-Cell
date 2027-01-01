"""How the program feels in the hands (docs/progress/1.0/k2-first-feel.md): the people, the moments, the questions, the form of the report and
the measures stand in feel.json. The driver hands the form out as the last question of a unit and takes the answer back with `taken`.

    python -B renderer/shell/k2_reference/feel.py form                       the form, as a solver or a second reader gets it
    python -B renderer/shell/k2_reference/feel.py take FILE [UNIT]           whether a second reader's list fits the form; keeps it with the unit
    python -B renderer/shell/k2_reference/feel.py read EVIDENCE [--blind] [--record FOLDER]    what one part of a unit left about it
    python -B renderer/shell/k2_reference/feel.py gather RUN --out FOLDER [--failed UNIT]... [--passed UNIT]...    one list from all units (feel_list.py)
    python -B renderer/shell/k2_reference/feel.py check LIST                 whether every row of that list is closed or has its choice

`read` prints the answers, the report, the measures that the driver's evidence and the program's own record give, and by name those that
they do not, each with the reason. The record is looked for where the unit's file says, or in the folder of private records that is given;
no number comes from one that is not whole. With `--blind` the solver's report is left out, for a second reader, who writes a list
before seeing the first one. All of it is private like the evidence. Nothing here judges, and no score comes out of it.

Standard library only.
"""
from __future__ import annotations

import json
import re
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import record  # noqa: E402

FEEL = check.load(HERE / "feel.json")
FORM = FEEL["report"]
HAND = {"press": "keyboard", "hold": "keyboard", "release": "keyboard", "type": "keyboard",
        "move": "pointer", "click": "pointer", "drag": "pointer", "scroll": "pointer"}  # a wait belongs to neither


def taken(answer: str) -> tuple[dict | None, list[str]]:
    """The report in an answer, or None, and what keeps it from being the form, in words that hold nothing of the answer."""
    try:
        report = json.loads(answer[answer.index("{"):answer.rindex("}") + 1])
    except (ValueError, RecursionError):
        return None, ["it holds no JSON object"]
    if set(report) != set(FORM):
        return None, [f"the object has other parts than {', '.join(FORM)}"]
    faults = []
    for part, wanted in FORM.items():
        rows, fields = report[part], wanted["fields"]
        if not isinstance(rows, list) or len(rows) > wanted["most"]:
            faults.append(f"`{part}` is no list of at most {wanted['most']}")
            continue
        for number, row in enumerate(rows, 1):
            if not isinstance(row, dict) or set(row) != set(fields):
                faults.append(f"number {number} of `{part}` has other fields than {', '.join(fields)}")
                continue
            for name, kind in fields.items():
                fits = row[name] in kind if isinstance(kind, list) else type(row[name]) is bool if kind == "yes or no" else \
                    isinstance(row[name], str) and bool(row[name].strip())
                if not fits:
                    faults.append(f"`{name}` in number {number} of `{part}` is not {'one of its words' if isinstance(kind, list) else 'a ' + kind}")
    return (None if faults else report), faults


def measures(rows: list[dict]) -> dict[str, dict]:
    """What the driver's rows say of each measure that they can give."""
    looks, inputs = [row for row in rows if row["kind"] == "seen"], [row for row in rows if row["kind"] == "input"]
    grown = next((look for look in looks if look["journal"][0] > looks[0]["journal"][0]), None)
    before = [row for row in rows if grown and row["n"] < grown["n"]]
    answers = [look["answer"] for look in looks if look["answer"] is not None]
    hands = [hand for row in inputs if (hand := HAND.get(row["action"]["do"]))]
    same, last, moved = 0, None, False
    for row in rows:
        if row["kind"] == "input":
            moved = moved or row["action"]["do"] not in ("wait", "move")
        elif row["kind"] == "seen":
            same, last, moved = same + (moved and row["frame"] == last), row["frame"], False
    return {
        "first turn": {"seconds": next((row["active"] for row in reversed(before) if row["kind"] == "became"), None),
                       "decisions": sum(row["kind"] == "decision" for row in before) if grown else None,
                       "actions": sum(row["kind"] == "input" for row in before) if grown else None},
        "answer": {"middle": statistics.median(answers) if answers else None, "longest": max(answers, default=None), "of": len(answers)},
        "wrong tries": {"lists refused": sum(row["kind"] == "refused" for row in rows),
                        "actions not done": sum(row["kind"] == "became" and row["outcome"] != "done" for row in rows),
                        "lists without a change": same},
        "hand changes": {"times": sum(one != other for one, other in zip(hands, hands[1:])), "actions": len(hands)}}


# ---- what the program's own record gives -------------------------------------------------------------------------------

PRESSED = ("press", "hold", "type", "click", "drag", "scroll")  # of a hold only the beginning; a wait and a move of the pointer are none
PREVIEW, UNNAMED = "a preview", "unnamed"
# The steps back, by the command that makes them. The last one goes both ways, and the record does not say which.
BACK = {"session.undo": "undone", "session.undo.partial": "undone inside an entry",
        "desk.undo": "changes of steps, macros, roles or records undone", "layout.undo": "layout changes undone",
        "session.checkpoint.restore": "back to a kept place", "session.rollback": "steps of moves in the history, back or forward"}
# What the window refuses before the host hears of it (HostLibrary.Evidence, numbers 4 to 7).
WINDOW = {4: "a key while commits are paused", 5: "a key while a refused text is held", 6: "a key that the host did not take",
          7: "a click on the picture"}
LAYOUT = "work.layout.set"  # the window sends it by itself a moment after the panes moved, and then no press or event stands in its row
CODE = re.compile(r"`([A-Z0-9]+:[a-z_]+\.[a-z0-9_]+)`")  # in the list of all error codes
CODES = check.ROOT / "docs" / "language" / "errors.md"


def private(folder: Path, rows: list[dict], root: Path | None) -> tuple[Path, Path]:
    """The two files of the part's private record, if it was kept whole. `root` is the folder of private records, else the unit's file says it."""
    last = next((row for row in reversed(rows) if row["kind"] == "record"), None)
    if last is None:
        raise record.Damaged("the unit has no private record")
    if last["state"] != "kept":
        raise record.Damaged(f"the private record is {last['state'] if last['state'] in ('lost', 'open') else 'not closed'}")
    if last["segment"] != 1:
        raise record.Damaged("no one private record holds the whole attempt")
    unit = folder.parent / "unit.json"
    if root is None and unit.is_file() and (kept := check.load(unit).get("record")):
        root = Path(kept["folder"])
    name = next(row["pins"]["unit"] for row in rows if row["kind"] == "began").replace("/", ".")
    for place in root.glob(f"{name}.{folder.name}-1-*") if root else ():
        files = [place / f"{one}.jsonl" for one in ("stream", "choices")]
        if all(path.is_file() and [path.stat().st_size, record.sha(path.read_bytes())] == last["files"][path.stem] for path in files):
            return files[0], files[1]
    raise record.Damaged("the private record that the evidence names is not there, or not as it was kept")


def recorded(stream: Path, choices: Path, rows: list[dict]) -> dict[str, dict | None]:
    """What the program's own record says of each measure that it can give. A thing is done when a command left an action in the journal, unless
    the window sent it by itself; the presses are the driver's, so a chord is one. Seconds are counted inside of one launch, from its first picture on, and hold the thinking."""
    import pictures  # only here: the driver needs nothing of it
    _, said = pictures.read_chain(stream, pictures.STREAM_FMT)
    _, mine = pictures.read_chain(choices, pictures.CHOICES_FMT)
    table = check.Table()
    names = {record.sha(name.encode()): name for name in (*table.rows, *table.drafts)}
    whys = {record.sha(code.encode()): code for code in CODE.findall(CODES.read_text(encoding="utf-8"))}
    window = {record.sha(number.to_bytes(4, "little")): name for number, name in WINDOW.items()}
    for launch in dict.fromkeys(body["id" if body["kind"] == "copy" else "launch"] for body in said):  # a practice copy has a number of its own
        if not any(body["kind"] == "stop" and body["launch"] == launch and body["lost"] == 0 for body in said):
            raise record.Damaged(f"rows of the program may be missing in launch {launch >> 32 or launch}")
    does = {row["n"]: row["action"]["do"] for row in rows if row["kind"] == "input"}
    nothing = {body["press"] for body in mine if body["kind"] == "pressed" and body["outcome"] == "undone"}
    events = [(body["launch"], body["at"], "press", body) for body in mine if body["kind"] == "press" and does[body["row"]] in PRESSED and body["press"] not in nothing]
    events += [(body["launch"] >> 32 or body["launch"], body["at"], body["kind"], body) for body in said if body["from"] == "host"]
    began = {}
    for body in mine:
        if body["kind"] == "delivery":
            began.setdefault(body["launch"], body["at"])

    called, commands, steps, shown = {}, {}, {}, set()  # of each work: its name, its command's digest and its actions; and the previews
    itself = set()  # the works that the window began without a person
    done, previews, back, why = [], [], dict.fromkeys(BACK.values(), 0), {}
    refused = {"commands refused": 0, "commands failed": 0, "refused by the window": 0, "research refused": 0}
    spans, before = {}, None

    def because(command: str, reason: str) -> None:
        why[command, reason] = why.get((command, reason), 0) + 1

    def span(of: str, at: int) -> dict:
        start, spans[of] = spans[of], [at, 0, 0]
        return {"presses": start[1], "refused": start[2], "seconds": None if start[0] is None else round((at - start[0]) / 1e9, 1)}

    for launch, at, kind, body in sorted(events, key=lambda one: one[:2]):
        if launch != before:
            before, spans = launch, {of: [began.get(launch), 0, 0] for of in ("done", PREVIEW)}
        work = body["launch"], body.get("work", "dispatch"), body.get("id")
        turned = False
        if kind == "press":
            for one in spans.values():
                one[1] += 1
        elif kind == "begin":
            commands[work] = body["launch"], body["command"] or work
            if commands[work] in called:  # the job of a command goes on under its name
                called[work] = called[commands[work]]
        elif kind == "dispatch":
            called[work] = called[commands[work]] = names.get(body["row"], UNNAMED)
            if called[work] == LAYOUT and not body["press"] and not body["events"]:
                itself.add(work)
        elif kind == "action":
            steps[work] = steps.get(work, 0) + 1
        elif kind == "end":
            name = called.get(work)
            if fate := {"refused": "commands refused", "failed": "commands failed"}.get(body["fate"]):
                refused[fate], turned = refused[fate] + 1, True
            if work in steps and work not in itself:
                found = {"command": name} | span("done", at)
                spans[PREVIEW] = [at, 0, 0]
                if name:  # a step of a recording that is played back has none
                    done.append(found)
                if name in BACK:
                    back[BACK[name]] += steps[work]
        elif kind == "refused":
            if body["id"] == 0:
                refused["refused by the window"], turned = refused["refused by the window"] + 1, True
                because(window.get(body["command"], UNNAMED), "the window says it")
            else:
                because(called.get(work) or UNNAMED, whys.get(body["command"], UNNAMED))
        elif kind == "rrefused":
            refused["research refused"], turned = refused["research refused"] + 1, True
            because(names.get(body["row"], UNNAMED), whys.get(body["command"], UNNAMED))
        elif kind == "rbegin":
            called["research", *work] = names.get(body["row"], UNNAMED)
        elif kind == "rend" and body["fate"] in ("refused", "failed"):
            refused[f"commands {body['fate']}"], turned = refused[f"commands {body['fate']}"] + 1, True
            because(called.get(("research", *work), UNNAMED), UNNAMED)
        elif kind == "look" and (body["launch"], body["previews"]) not in shown:
            shown.add((body["launch"], body["previews"]))
            previews.append({"command": PREVIEW} | span(PREVIEW, at))
        for one in spans.values():
            one[2] += turned

    def of(field: str) -> dict | None:
        numbers = [one[field] for one in previews if one[field] is not None]
        return {"first": numbers[0], "middle": statistics.median(numbers), "most": max(numbers)} if numbers else None

    times = {}
    for one in (*done, *previews):
        times.setdefault(one["command"], []).append({name: value for name, value in one.items() if name != "command"})
    return {
        "first thing done": done[0] if done else None,
        "to a preview": {"times": len(previews), "presses": of("presses"), "seconds": of("seconds")},
        "refused by the program": refused | {"what": [{"command": command, "why": reason, "times": number} for (command, reason), number in why.items()]},
        "ways back": back,
        "again": {name: {"times": len(all_), "first": all_[0], "second": all_[1], "fifth": all_[4] if len(all_) > 4 else None}
                  for name, all_ in times.items() if len(all_) > 1 and name != UNNAMED}}


RECORDED = ("first thing done", "to a preview", "refused by the program", "ways back", "again")


def read(folder: Path, blind: bool = False, root: Path | None = None) -> dict:
    rows = record.read(folder)[0]
    report = next((row for row in reversed(rows) if row["kind"] == "report"), None)
    missing = {one["name"]: one["needs"] for one in FEEL["measures"] if one["from"] == "recorder"}
    try:
        found = recorded(*private(folder, rows, root), rows)
        missing = {name: needs for name, needs in missing.items() if name not in found}
    except (record.Damaged, ValueError) as error:  # neither names a path
        found, missing = {}, missing | dict.fromkeys(RECORDED, str(error))
    return {"answers": [{"moment": row["moment"], "said": row["text"]} for row in rows if row["kind"] == "answer" and row["moment"] != "the end"],
            "report": "left out" if blind else report and (report["report"] or {"does not fit": report["faults"]}),
            "measures": measures(rows) | found, "missing": missing}


def main(argv: list[str]) -> int:
    more = [one for one in argv[2:] if one != "--blind"]
    if argv == ["form"]:
        print(check.marked((HERE / "solver_prompt.md").read_text(encoding="utf-8"), "report"))
    elif len(argv) == 2 and argv[0] == "take":
        faults = taken(Path(argv[1]).read_text(encoding="utf-8"))[1]
        print("\n".join(faults) or "it fits")
        return int(bool(faults))
    elif len(argv) > 1 and argv[0] == "read" and (len(more) == 0 or len(more) == 2 and more[0] == "--record"):
        print(json.dumps(read(Path(argv[1]), "--blind" in argv, Path(more[1]) if more else None), indent=1))
    elif argv[:1] in (["gather"], ["check"]) or argv[:1] == ["take"] and len(argv) == 3:
        import feel_list  # it needs the driver, which needs this file
        return feel_list.main(argv)
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
