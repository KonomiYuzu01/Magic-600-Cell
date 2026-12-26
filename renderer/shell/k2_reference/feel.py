"""How the program feels in the hands (docs/progress/1.0/k2-first-feel.md): the people, the moments, the questions, the form of the report and
the measures stand in feel.json. The driver hands the form out as the last question of a unit and takes the answer back with `taken`.

    python -B renderer/shell/k2_reference/feel.py form                       the form, as a solver or a second reader gets it
    python -B renderer/shell/k2_reference/feel.py take FILE                  whether a second reader's list fits the form
    python -B renderer/shell/k2_reference/feel.py read EVIDENCE [--blind]    what one part of a unit left about it

`read` prints the answers, the report, the measures that the driver's evidence gives, and by name those that it does not: they need the
program's own recorder, which is not there yet. With `--blind` the solver's report is left out, for a second reader, who writes a list
before seeing the first one. All of it is private like the evidence. Nothing here judges, and no score comes out of it.

Standard library only.
"""
from __future__ import annotations

import json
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
        return None, [f"the object has other parts than {' and '.join(FORM)}"]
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


def read(folder: Path, blind: bool = False) -> dict:
    rows = record.read(folder)[0]
    report = next((row for row in reversed(rows) if row["kind"] == "report"), None)
    return {"answers": [{"moment": row["moment"], "said": row["text"]} for row in rows if row["kind"] == "answer" and row["moment"] != "the end"],
            "report": "left out" if blind else report and (report["report"] or {"does not fit": report["faults"]}),
            "measures": measures(rows),
            "missing": {one["name"]: one["needs"] for one in FEEL["measures"] if one["from"] == "recorder"}}


def main(argv: list[str]) -> int:
    if argv == ["form"]:
        print(check.marked((HERE / "solver_prompt.md").read_text(encoding="utf-8"), "report"))
    elif len(argv) == 2 and argv[0] == "take":
        faults = taken(Path(argv[1]).read_text(encoding="utf-8"))[1]
        print("\n".join(faults) or "it fits")
        return int(bool(faults))
    elif len(argv) in (2, 3) and argv[0] == "read" and argv[2:] in ([], ["--blind"]):
        print(json.dumps(read(Path(argv[1]), bool(argv[2:])), indent=1))
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
