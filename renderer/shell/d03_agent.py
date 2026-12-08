"""ADR-D03's solve test: the messages its solver agents read and the reading of their replies.

An agent plays one unit. It is a tool-less model session that reads only these messages, so they are the whole of what
it is told; they live here, in the repository, beside the driver whose formats they name.

1. `first`: the unit's brief and the script rules. The agent replies with attempt 1's script.
2. `after`, attempt 1: that attempt's screen records. The agent replies with its answer for attempt 1 (only when a
   record shows the value), its findings and friction, and, if it wants one, attempt 2's script.
3. `after`, attempt 2: attempt 2's records. The agent replies with its answer for attempt 2, its findings and friction.

`split` turns a reply into the files the run takes: a script (`solve_test.SCRIPT_FORMAT`) and, after each played
attempt, one answer file (`solve_test.ANSWER_FORMAT`) for the VM with the answer (null when none was given), the
findings and the friction; the VM copies them into the answered record, which the report reads (F-1). A script carries
no answer, findings or friction: they come after play, from the records (E-F1). A reply that breaks a rule is refused with its reason,
and `again` asks for it once more.

No message names a key, a chord or a binding by way of example: the keys an agent knows are the ones its brief lists,
which are the program's own bindings for the levels the profile has passed. The rules give the grammar of a key's
name only.

    python -B renderer/shell/d03_agent.py first --brief BRIEF.json --out MESSAGE.txt
    python -B renderer/shell/d03_agent.py after --unit P/F --attempt N --script SCRIPT.json [--dumps DUMPS.jsonl]
        [--status TEXT] --out MESSAGE.txt
    python -B renderer/shell/d03_agent.py split --unit P/F --after N --reply REPLY.txt --out FOLDER
    python -B renderer/shell/d03_agent.py again --reason TEXT --out MESSAGE.txt

Standard library only.
"""
from __future__ import annotations

import argparse
import json
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import solve_test  # noqa: E402

REPLY_FORMAT = "magic600-d03-agent-reply/1"
MODIFIERS = ("Ctrl", "Shift", "Alt")
# The key names the D02 player presses (Godot's names, OS.FindKeycodeFromString), in the order the rules list them.
KEY_NAMES = ("A to Z, 0 to 9, F1 to F12, Space, Enter, Escape, Tab, Backspace, Delete, Home, End, PageUp, PageDown, "
             "Up, Down, Left, Right, Comma, Period, Slash, Minus, Equal")
KEYS = frozenset([chr(c) for c in range(ord("A"), ord("Z") + 1)] + [str(d) for d in range(10)]
                 + [f"F{n}" for n in range(1, 13)]
                 + "Space Enter Escape Tab Backspace Delete Home End PageUp PageDown Up Down Left Right Comma Period "
                   "Slash Minus Equal".split())

INTRO = """You are taking part in a usability test of a desktop program. Use no tools at all: do not read files, run \
commands, search or fetch anything. Work only from this message, and later from the screen records we send you. Reply \
with one JSON object and nothing else.

The program is a solving tool for a four-dimensional twisty puzzle built on the 600-cell. You are a solver of the \
profile "{profile}": you have passed the levels whose cards are in the brief below. Each card lists the commands its \
level taught you and the keys the program binds to them, and the brief lists the glossary terms you know. Nothing else \
about the program is given to you; the screen tells you the rest.

How the test works:
- You write a script of input steps. It is played once, unchanged, in a fresh copy of the program. The screen is \
recorded as text at the start, after each step you mark, and after the last step.
- Then you get those records. If a record shows the value your task asks for, you give it as your answer for that \
attempt. You may also write one revised script (attempt 2), which is played again from a fresh start; after it you get \
its records and may answer from them. There is no third script, and each attempt takes one answer at most.
- This is attempt 1. You cannot see the screen yet, so the script has to look as well as act: mark the steps whose \
screens you want to read, and spend your records where the screen will tell you something.

Your unit: {unit}
Your task: {task}

The brief, as JSON:
{brief}

{rules}

Reply with the script only: one JSON object with "attempt": 1."""

RULES = """The script is one JSON object with only these fields:
{{"format": "{script_format}", "unit": "{unit}", "attempt": N, "steps": [...], "note": "..."}}
"format", "unit", "attempt" and "steps" are required; "note" is optional and short.

Each step is one object with exactly one of these fields, and optionally "dump": true:
- "chord": a key pressed and released. Write the key's name; for a key pressed with modifiers, write each modifier \
(Ctrl, Shift or Alt) before the key's name, joined by "+". Key names: {key_names}.
- "text": characters typed, one key press each, as a keyboard types them. A text field that has the keyboard focus \
receives them; when no text field has the focus, the program receives each character as a key press.
- "hold", and later "release": a key held down, then let go, named as for "chord".
- "click": a control clicked by its visible text, written exactly as a screen record shows it: a button's text, a \
tab's title or an orbit rail cell's name. Nothing else is clicked by text. The one visible control with that text is \
clicked; if none or more than one has it, nothing is clicked. Each record's "since" lists the steps played since the \
record before, and gives each click's outcome there: clicked, not found, or ambiguous with how many matched.
- "wait_ms": a pause, in milliseconds from 0 to {max_wait}.
- "pointer": the mouse, one act a step: "move", "press" or "release". A move names where to: \
{{"pointer": "move", "at": [x, y]}} goes to a place in the Global view, with x and y as fractions of the view's \
opening from 0 to 1, across and down; add "in": "local" for the Local view. {{"pointer": "move", "to": "Code"}} goes \
onto a control by its name, and the editor's text is named Code. {{"pointer": "press"}} and \
{{"pointer": "release"}} press and let go the left button where the pointer is, and carry nothing else. A press, \
then moves, then a release make a drag; a press and a release at one place make a click there.
"dump": true records the screen after that step. The start and the last step are always recorded.

Limits, checked before anything plays: 1 to {max_steps} steps, and at most {max_dumps} screen records in all (the start, \
the marked steps and the last step). A script that breaks a rule is refused and not played."""

AFTER = """Attempt {attempt} was played. {head}

{records}Reply with one JSON object with only these fields:
{{"format": "{reply_format}", "unit": "{unit}", "attempt": {attempt}, "answer": ..., "findings": [...], \
"friction": [...],{script_field} "note": "..."}}
"format", "unit" and "attempt" are required; the others are optional.
- "answer": the value your task asks for, exactly as a record shows it (a whole number, or a word or name as written \
there). Give it only if one of these records shows it, and leave it out otherwise. It is your one answer for attempt \
{attempt}{last}.
- "findings": the problems in the program that these records show{new}, each one short sentence: what you saw, on \
which record, and why it is wrong. Kinds of problem to look for: a missing or wrong state, a command you cannot reach, \
a key that does not do what your brief says it does, text too long for its place, something told apart by \
colour alone, a wrong default, a step of a flow that breaks, and a screen that suggests which move to make. Report \
only what a record shows.
- "friction": the places where you wanted to do something and could not, each {{"step": N, "wanted": "...", \
"tried": "...", "answer": "the screen's answer, word for word"}}.
{script_rule}- "note": anything else, briefly.

Reply with the JSON object only."""

SCRIPT_RULE = """- "script": attempt 2, a revised script, played once from a fresh start; leave it out if you want no \
second attempt. After it is played you get its records and may give one more answer. The script's rules are the same \
as for attempt 1, with "attempt": 2:

{rules}
"""

AGAIN = """Your reply was refused before anything played: {reason}
Reply again with the corrected JSON object only; nothing else changes."""


class Refused(ValueError):
    """A reply that breaks a rule: nothing of it is written or played."""


def rules(unit: str) -> str:
    caps = solve_test.CAPS
    return RULES.format(script_format=solve_test.SCRIPT_FORMAT, unit=unit, key_names=KEY_NAMES, max_wait=60_000,
                        max_steps=caps["steps"], max_dumps=caps["dumps"])


def first(brief: dict) -> str:
    """Attempt 1's message: the brief and the script rules."""
    if brief.get("format") != solve_test.BRIEF_FORMAT:
        raise ValueError(f"a brief is {solve_test.BRIEF_FORMAT}")
    return INTRO.format(profile=brief["profile"], unit=brief["unit"], task=brief["task"],
                        brief=json.dumps(brief, ensure_ascii=False, separators=(",", ":")), rules=rules(brief["unit"]))


def after(unit: str, attempt: int, asked: int, dumps: list[str], status: str | None = None) -> str:
    """The message after an attempt played: its records (dumps.jsonl lines, each with "since"), what to reply, and,
    after attempt 1, attempt 2's rules."""
    if attempt not in (1, 2):
        raise ValueError("an attempt is 1 or 2")
    if dumps:
        head = (f"Here are its screen records, one JSON object per line, in order: the start, each step you marked, and "
                f"the last step ({len(dumps)} of the {asked} your script asked for). Each record's \"since\" lists the "
                f"steps played since the record before it.")
        records = "\n".join(dumps) + "\n\n"
    else:
        head = "No screen records came back from it" + (f" ({status})." if status else ".")
        records = ""
    two = attempt == 1
    return AFTER.format(attempt=attempt, head=head, records=records, reply_format=REPLY_FORMAT, unit=unit,
                        script_field=' "script": {...},' if two else "",
                        last="" if two else ", and your last",
                        new="" if two else " that you did not report for attempt 1",
                        script_rule=SCRIPT_RULE.format(rules=rules(unit)) if two else "")


def again(reason: str) -> str:
    return AGAIN.format(reason=reason)


def reply_object(text: str) -> dict:
    """The one JSON object a reply holds (a reply may wrap it in prose or a code fence; the object is what counts)."""
    start, end = text.find("{"), text.rfind("}")
    if start < 0 or end < start:
        raise Refused("the reply holds no JSON object")
    try:
        doc = json.loads(text[start:end + 1])
    except json.JSONDecodeError as error:
        raise Refused(f"the reply is not one JSON object ({error.msg} at character {error.pos})") from None
    if not isinstance(doc, dict):
        raise Refused("the reply is not one JSON object")
    return doc


def chord_name(value: str) -> bool:
    parts = value.split("+")
    return all(part in MODIFIERS for part in parts[:-1]) and parts[-1] in KEYS


def check_script(doc: object, unit: str, attempt: int) -> str:
    """A script as the driver loads it (solve_test.load_script), for this unit and attempt, with key names the player
    presses and no answer, findings or friction; answers its text for script-<attempt>.json. Nothing is written to the
    unit's folder here: the driver's check reads a copy in a temporary folder (R-m1)."""
    if not isinstance(doc, dict):
        raise Refused(f"attempt {attempt}'s script is not a JSON object")
    if doc.get("attempt") != attempt:
        raise Refused(f"the script's \"attempt\" is {doc.get('attempt')!r}; this is attempt {attempt}")
    extra = sorted({"answer", "findings", "friction"} & set(doc))
    if extra:
        raise Refused(f"a script holds no {', '.join(repr(name) for name in extra)}: they come after play")
    if not isinstance(doc.get("steps"), list):  # R-M2: a refusal, never a TypeError
        raise Refused("the script's \"steps\" is a list of steps")
    for n, step in enumerate(doc["steps"], 1):
        for kind in ("chord", "hold", "release"):
            if isinstance(step, dict) and isinstance(step.get(kind), str) and not chord_name(step[kind]):
                raise Refused(f"step {n}: no key is named {step[kind]!r}; the key names are {KEY_NAMES}")
    text = json.dumps(doc, ensure_ascii=False, indent=1) + "\n"
    if solve_test.leaks(text):
        raise Refused("the script holds a word the test reserves; write it another way")
    with tempfile.TemporaryDirectory() as scratch:
        path = Path(scratch) / f"script-{attempt}.json"
        path.write_text(text, encoding="utf-8")
        try:
            solve_test.load_script(path, unit)
        except ValueError as error:
            raise Refused(str(error).replace(path.name + ": ", "")) from None
    return text


def split(text: str, unit: str, after_attempt: int, folder: Path) -> dict[str, Path]:
    """Reads a reply and writes its files. after_attempt 0 is the reply to the first message (attempt 1's script);
    1 and 2 are the replies after those attempts played. Returns the files written, by kind."""
    if after_attempt not in (0, 1, 2):
        raise ValueError("a reply follows attempt 1 or 2, or is the first (0)")
    doc = reply_object(text)
    if after_attempt == 0:
        return write(folder, {"script": ("script-1.json", check_script(doc, unit, 1))})
    allowed = {"format", "unit", "attempt", "answer", "findings", "friction", "note"} | (
        {"script"} if after_attempt == 1 else set())
    if doc.get("format") != REPLY_FORMAT or set(doc) - allowed:
        raise Refused(f"the reply is {REPLY_FORMAT} with only {', '.join(sorted(allowed))}")
    if doc.get("unit") != unit or doc.get("attempt") != after_attempt:
        raise Refused(f"the reply names {doc.get('unit')!r} attempt {doc.get('attempt')!r}; this is {unit} attempt "
                      f"{after_attempt}")
    findings, friction, note = doc.get("findings", []), doc.get("friction", []), doc.get("note")
    if not isinstance(findings, list) or not all(isinstance(item, str) for item in findings):
        raise Refused("\"findings\" is a list of sentences")
    if not isinstance(friction, list) or not all(isinstance(item, dict) for item in friction):
        raise Refused("\"friction\" is a list of objects")
    if note is not None and not isinstance(note, str):
        raise Refused("\"note\" is a sentence")
    answer = doc.get("answer")
    if answer is not None and (isinstance(answer, bool) or not isinstance(answer, (str, int)) or answer == ""):
        raise Refused("\"answer\" is a whole number or a word, as a record shows it")
    # N1: the agent's own words (answer, findings, friction, note) are not checked for reserved words: an agent cannot
    # leak what it does not know, and a plain finding must not cost the attempt its answer (solve_test.AGENT_FIELDS).
    # R-m1: everything is checked before the folder is made, so a refused reply writes nothing.
    files: dict[str, tuple[str, str]] = {}
    if "script" in doc:
        files["script"] = ("script-2.json", check_script(doc["script"], unit, 2))
    # F-1: one answer file per played attempt, with its answer (null when none was given), findings and friction.
    files["answer"] = (f"answer-{after_attempt}.json", json.dumps(
        {"format": solve_test.ANSWER_FORMAT, "unit": unit, "attempt": after_attempt, "answer": answer,
         "findings": findings, "friction": friction, **({"note": note} if note else {})},
        ensure_ascii=False, indent=1) + "\n")
    return write(folder, files)


def write(folder: Path, files: dict[str, tuple[str, str]]) -> dict[str, Path]:
    """Writes checked files into the unit's folder, made only now; answers their paths by kind."""
    folder.mkdir(parents=True, exist_ok=True)
    written = {}
    for kind, (name, text) in files.items():
        written[kind] = folder / name
        written[kind].write_text(text, encoding="utf-8")
    return written


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    sub = parser.add_subparsers(dest="action", required=True)
    one = sub.add_parser("first")
    one.add_argument("--brief", type=Path, required=True)
    one.add_argument("--out", type=Path, required=True)
    two = sub.add_parser("after")
    two.add_argument("--unit", required=True)
    two.add_argument("--attempt", type=int, required=True)
    two.add_argument("--script", type=Path, required=True)
    two.add_argument("--dumps", type=Path)
    two.add_argument("--status")
    two.add_argument("--out", type=Path, required=True)
    three = sub.add_parser("split")
    three.add_argument("--unit", required=True)
    three.add_argument("--after", type=int, required=True)
    three.add_argument("--reply", type=Path, required=True)
    three.add_argument("--out", type=Path, required=True)
    four = sub.add_parser("again")
    four.add_argument("--reason", required=True)
    four.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.action == "first":
        text = first(json.loads(args.brief.read_text(encoding="utf-8")))
    elif args.action == "after":
        script, _ = solve_test.load_script(args.script, args.unit)
        dumps = [line for line in args.dumps.read_text(encoding="utf-8").splitlines() if line.strip()] \
            if args.dumps and args.dumps.is_file() else []
        text = after(args.unit, args.attempt, solve_test.dump_count(script["steps"]), dumps, args.status)
    elif args.action == "again":
        text = again(args.reason)
    else:
        try:
            written = split(args.reply.read_text(encoding="utf-8"), args.unit, args.after, args.out)
        except (Refused, ValueError) as error:  # R-m3: an --after outside 0 to 2 is the caller's error
            print(f"refused: {error}")
            return 2
        for kind, path in written.items():
            print(f"{kind}: {path}")
        return 0
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(text, encoding="utf-8")
    print(f"{args.out} ({len(text.encode('utf-8'))} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
