"""ADR-D03 E10: the glance test's kit (ADR-D03.63; ADR-D01 revision 4, section 6, experiment 1).

The kit is tools/looklab/data/learn/glance.json: the card's six questions, the states of the sample's solving surface
with the truth of each, the appearance arms (both families; normal, the three colour-vision simulations and high
contrast; the compact density), the other arm of each of the two comparisons the test settles (D17: the rail with a
tick every five cells, ADR-D03.31; the strip as a row with the views stacked, ADR-D03.27), the screening protocol and
the owner's card. A frame is one state under one arm.

This file makes the frames and reads them:

- `frames(kit)` lists every frame: its id, its state, its arm, the window script that shows it and the dump of that
  script that is the frame's.
- `script(kit, state)` is a state's window script (renderer/shell/d02_scripts/d03-e-glance-<state>.json): the state's
  rows, then each arm in turn, each held for the kit's wait. The capture workflow plays the scripts on a Windows
  runner, and its pictures are the frames' pictures. `--write` writes the scripts; `--check` says whether they are
  current.
- `truth(dump)` reads from a frame's dump what the screen says: the working orbit and the orbits locked as a whole
  from the rail, where the Wanted piece is and the Target frame from the strip, and the Draft line's lit route mark
  (E11's dump field). `expect` is each script's expectation: every frame's dump says what the kit states for its
  state, under the arm the frame names, at the kit's density; the rail has ticks and the views are stacked in the
  frames of those arms only, and a script leaves the sample with no ticks and the views side by side.
- `brief(kit)` is what a screening agent is given: the questions and their answer forms, and nothing else.
- `score(kit, answers)` scores answers against the kit's truth, by question and by arm, against the pass bar, and
  sets each comparison's two arms side by side on the questions that comparison's instrument answers.

    python renderer/shell/glance.py --frames            the frame list
    python renderer/shell/glance.py --brief             the screening agent's brief
    python renderer/shell/glance.py --write | --check   the window scripts
    python renderer/shell/glance.py --score FILE        score a file of answers ({frame id: {question id: answer}})

Standard library only; it calls no model. A screening result is not the glance test: that is the owner's card.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
KIT = ROOT / "tools" / "looklab" / "data" / "learn" / "glance.json"
PRESETS = ROOT / "tools" / "looklab" / "data" / "design" / "tuning-presets.json"
SCRIPTS = HERE / "d02_scripts"
FORMAT = "magic600-d03-glance-kit/1"
QUESTIONS = ("working", "locked", "wanted", "frame", "route", "next")
PREFIX = "d03-e-glance-"
RESOLUTION = "2000x1200"
START_MS = 2000
SIMULATIONS = ("protan", "deutan", "tritan")
# What the screen spells: a rail cell's lock line, the strip's Wanted place and its Target frame.
WHOLE = re.compile(r"^(O\d\d) lock: whole orbit$")
PLACE = re.compile(r"^(?:at (p\d{4})|in (Target|A|B))$")
FRAME_WORDS = ("Home", "Captured")
FINDER = "overlay:CommandPalette"
# D17: the comparison arms. The rail's tick arm is the one arm no row of the product sets: a script's "arm" step
# switches it (D02Driver.RailTicksArm), and with it on a tick stands before every fifth cell of the rail's 35
# (RailTicks.Every). The strip's row arm is the pair stacked, which the sample's own layout rows set.
RAIL_TICKS = "rail.ticks"
TICKS = [5, 10, 15, 20, 25, 30]
PAIRS = ("side", "stacked")


def load(path: Path = KIT) -> dict:
    kit = json.loads(path.read_text(encoding="utf-8"))
    found = problems(kit)
    if found:
        raise ValueError("the glance kit: " + "; ".join(found))
    return kit


def presets(path: Path | None = None) -> dict | None:
    """{preset id: its family} of the shipped tuning presets, or None where the file is missing or is no preset file
    (the read of block 7's capture fix): the kit's check then names a problem and raises nothing."""
    try:
        rows = json.loads((path or PRESETS).read_text(encoding="utf-8"))["presets"]
        return {row.get("id"): row.get("family") for row in rows}
    except (OSError, ValueError, LookupError, TypeError, AttributeError):
        return None


def problems(kit: dict) -> list[str]:
    """The kit's own rules: the six questions in the experiment's order, one required answer, frames within the cap,
    every state with a whole truth, and a card of the kit's own frames."""
    found = []
    if kit.get("format") != FORMAT:
        return [f"not {FORMAT}"]
    questions = kit.get("questions", [])
    if tuple(q.get("id") for q in questions) != QUESTIONS:
        found.append("the questions are not the experiment's six, in its order")
    if [q.get("id") for q in questions if "required" in q] != ["next"] or questions[-1].get("required") != "none":
        found.append("only the last question has a required answer, and it is none")
    if any(not q.get("ask") or not q.get("answer") for q in questions):
        found.append("a question has no words or no answer form")
    states = kit.get("states", [])
    ids = [state.get("id") for state in states]
    if not ids or len(set(ids)) != len(ids) or any(not re.fullmatch(r"s\d+", str(i)) for i in ids):
        found.append("the states' ids are not distinct s<n>")
    for state in states:
        stated = state.get("truth", {})
        if set(stated) != set(QUESTIONS[:-1]) or not re.fullmatch(r"O\d\d", str(stated.get("working"))) \
                or not isinstance(stated.get("locked"), list) or stated.get("locked") != sorted(set(stated.get("locked", [None]))) \
                or not re.fullmatch(r"p\d{4}|Target|A|B|unset", str(stated.get("wanted"))) \
                or stated.get("frame") not in FRAME_WORDS or stated.get("route") not in ("Draft", "Direct"):
            found.append(f"{state.get('id')}: its truth is not whole")
        if any(not (isinstance(row, list) and len(row) == 2 and isinstance(row[0], str)) for row in state.get("rows", [None])):
            found.append(f"{state.get('id')}: a row is not [command, argument]")
    # A family is shown by applying the shipped tuning preset of its own name (see steps), so each family has one.
    shipped = presets()
    if shipped is None:
        found.append("the shipped tuning presets do not read: " + PRESETS.relative_to(ROOT).as_posix())
    elif kit.get("family_row") != "tuning.preset.apply" or any(shipped.get(f) != f for f in kit.get("families", [])):
        found.append("a family is not the id of a shipped tuning preset of that family, applied by tuning.preset.apply")
    conditions = kit.get("conditions", [])
    named = [c.get("id") for c in conditions]
    if not named or named[0] != "normal" or len(set(named)) != len(named) or any(not re.fullmatch(r"[a-z]+(-[a-z]+)*", str(i)) for i in named) \
            or any(c.get("arm", RAIL_TICKS) != RAIL_TICKS or c.get("pair", PAIRS[1]) != PAIRS[1] for c in conditions) \
            or any(not (isinstance(row, list) and len(row) == 2 and isinstance(row[0], str))
                   for c in conditions for row in [*c.get("prepare", []), *c.get("rows", [None]), *c.get("after", [None])]):
        found.append("the conditions are not distinct arms after normal, each with its rows, and at most the rail's tick arm and the stacked pair")
    # A condition's `prepare` rows start a run that takes time (a sample program's run goes through the run queue),
    # so a wait of its own follows them. Its length is not the frames' wait, so a dump of it is never read as a frame.
    wait = kit.get("prepare_ms")
    if any("prepare" in c for c in conditions) and not (isinstance(wait, int) and not isinstance(wait, bool)
                                                         and 1000 <= wait <= 60000 and wait != kit.get("wait_ms")):
        found.append("the wait after a condition's prepare rows is not a second or more, apart from the frames' wait")
    # A comparison sets the built arm (normal) beside one other arm, on the questions its instrument answers; every
    # condition that is a comparison's arm belongs to one comparison.
    compared = kit.get("comparisons", [])
    others = [c.get("id") for c in conditions if "arm" in c or "pair" in c]
    if sorted(str(c.get("condition")) for c in compared) != sorted(map(str, others)) \
            or any(c.get("baseline") != "normal" or not c.get("clause") or not c.get("questions")
                   or not set(c.get("questions", [])) <= set(QUESTIONS[:-1]) for c in compared):
        found.append("a comparison is not normal against one comparison arm of the kit, on questions of the card")
    total = len(states) * len(kit.get("families", [])) * len(kit.get("conditions", []))
    if not 0 < total <= kit.get("frame_cap", 0) or kit.get("frame_cap") != 300:
        found.append(f"{total} frames against the cap of 300")
    if not found:
        known = {frame["id"] for frame in frames(kit)}
        card = kit.get("card", [])
        if len(card) != 4 or len(set(card)) != 4 or not set(card) <= known:
            found.append("the card is not four of the kit's frames")
    return found


def name(state: str) -> str:
    return PREFIX + state


def steps(kit: dict, state: dict) -> tuple[list[dict], dict[str, int]]:
    """A state's steps, and for each frame of it the dump that is the frame's: the dump of the arm's wait. A script
    writes one dump at its start and one after each step, so a step's dump has the step's number.

    Each family is named before its arms, the first one too: the product starts in the family of the system's light
    or dark setting (ADR-D01.50), so a script that only stepped to the next family would show the families in an
    order that depends on the machine. The row that names a family is the shipped tuning preset of its name.

    A condition's rows run before its wait and its `after` rows after it. A condition with an `arm` (D17: the rail's
    ticks) also switches that arm on before the wait and off after it, by the driver's "arm" step. A condition's
    `prepare` rows run first, with the kit's prepare wait after them: the row of a sample program starts a run in the
    run queue, and the run has to end before the next row can take what it prepared (the strip's row arm, as C20's
    script does it)."""
    def row(pair: list) -> dict:
        return {"command": pair[0]} if pair[1] is None else {"command": pair[0], "argument": pair[1]}

    out = [{"wait_ms": START_MS}] + [row(pair) for pair in state["rows"]]
    at: dict[str, int] = {}
    for family in kit["families"]:
        out.append(row([kit["family_row"], family]))
        for condition in kit["conditions"]:
            if condition.get("prepare"):
                out += [row(pair) for pair in condition["prepare"]]
                out.append({"wait_ms": kit["prepare_ms"]})
            out += [row(pair) for pair in condition["rows"]]
            if "arm" in condition:
                out.append({"arm": condition["arm"], "on": True})
            out.append({"wait_ms": kit["wait_ms"]})
            at[f"{state['id']}-{family}-{condition['id']}"] = len(out)
            if "arm" in condition:
                out.append({"arm": condition["arm"], "on": False})
            out += [row(pair) for pair in condition["after"]]
    return out, at


def script(kit: dict, state: dict) -> dict:
    return {"format": "magic600-d02-script/1", "name": name(state["id"]), "puzzle": "jumble-off",
            "resolution": RESOLUTION,
            "note": "ADR-D03 E10 in sample mode (ADR-D03.63): the glance kit's state " + state["id"] + ", shown under "
                    "each arm in turn (both families; normal, the three colour-vision simulations, high contrast, "
                    "the rail with a tick every five cells and the strip as a row with the views stacked). Written by "
                    "renderer/shell/glance.py from tools/looklab/data/learn/glance.json; each arm's wait is a frame, "
                    "and its dump says what the kit states for the state.",
            "steps": steps(kit, state)[0]}


def script_text(kit: dict, state: dict) -> str:
    doc = script(kit, state)
    head = [f'  {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)},' for key, value in doc.items() if key != "steps"]
    body = ",\n".join("    " + json.dumps(step, ensure_ascii=False) for step in doc["steps"])
    return "{\n" + "\n".join(head) + '\n  "steps": [\n' + body + "\n  ]\n}\n"


def frames(kit: dict) -> list[dict]:
    out = []
    for state in kit["states"]:
        at = steps(kit, state)[1]
        for family in kit["families"]:
            for condition in kit["conditions"]:
                frame = f"{state['id']}-{family}-{condition['id']}"
                out.append({"id": frame, "state": state["id"], "family": family, "condition": condition["id"],
                            "script": name(state["id"]), "dump": at[frame]})
    return out


def stated(kit: dict, state: str) -> dict:
    """A state's six answers: its truth, and the last question's required answer."""
    truth_ = next(s["truth"] for s in kit["states"] if s["id"] == state)
    return {**truth_, "next": kit["questions"][-1]["required"]}


def screen(dump: dict, group: str = "") -> list[str]:
    return [line for g, text in dump.get("lines", []) if g != FINDER and g.startswith(group) for line in str(text).splitlines()]


def truth(dump: dict) -> dict:
    """What a frame's dump says for the questions a screen can answer; None where it says nothing or two things. The
    route is the Draft line's lit mark (`d03.a.route`, E11). The last question's answer is the kit's required one,
    never a dump's."""
    rail = ((dump.get("d03") or {}).get("d") or {}).get("rail") or []
    working = [cell.get("id") for cell in rail if isinstance(cell, dict) and cell.get("working") is True]
    locked = sorted(m.group(1) for m in map(WHOLE.match, screen(dump, "rail")) if m)
    lines = screen(dump)
    places, kinds, unset = [], [], False
    for i, line in enumerate(lines):
        if line == "Wanted" or line.startswith("Wanted · "):
            after = lines[i + 1:i + 4]
            unset = unset or after[:1] == ["unset"]
            places += [m.group(1) or m.group(2) for m in map(PLACE.match, after) if m][:1]
        if line == "Target frame" or line.startswith("Target frame \u00b7 "):
            kinds += [word for word in lines[i + 1:i + 2] if word in FRAME_WORDS]
    return {"working": working[0] if len(working) == 1 else None,
            "locked": locked if len(rail) == 35 else None,
            "wanted": places[0] if len(set(places)) == 1 else "unset" if unset and not places else None,
            "frame": kinds[0] if len(set(kinds)) == 1 else None,
            "route": drawn(dump).get("route")}


def drawn(dump: dict) -> dict:
    """What the frame draws and no word says (`d03.a`, E11): the density, high contrast and the lit route mark."""
    return ((dump.get("d03") or {}).get("a")) or {}


def arm(dump: dict) -> dict:
    """The arm a dump shows: the theme family, the simulation held (or none), high contrast and the density; and for
    the comparisons (D17) the rail's cells with a tick before them, by their place in the rail, and the pair's
    arrangement."""
    rail = ((dump.get("d03") or {}).get("d") or {}).get("rail") or []
    return {"family": (dump.get("scene_look") or {}).get("theme"),
            "simulating": (dump.get("tuning") or {}).get("simulating"),
            "high_contrast": drawn(dump).get("high_contrast"), "density": drawn(dump).get("density"),
            "ticks": [i for i, cell in enumerate(rail) if isinstance(cell, dict) and cell.get("tick") is True],
            "pair": ((dump.get("d03") or {}).get("c_views") or {}).get("pair")}


def played(script: str) -> list | None:
    """A committed window script's steps, or None where the file is missing or is no script. d02_run hands an
    expectation its own data (the draft rows, the table's rows and the sample states) and never the script, so an
    expectation that holds its script to another file reads the script's file, as d02_run's own expectations do.
    The scripts read here (the fixtures' and the glance kit's) are played by name from d02_scripts/ and never from
    another path: d02_run.run's path= is for a driver that writes its own script, and no such driver plays these."""
    try:
        written = json.loads((SCRIPTS / (script + ".json")).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    return written.get("steps") if isinstance(written, dict) else None


def expect(script: str, dumps: list[dict]) -> list[str]:
    """A glance script's expectation: the script is the kit's, and each frame's dump is its wait's, shows the arm
    the frame names (the family, the simulation, high contrast; the rail's ticks and the stacked pair in the frames
    of those arms and in no other) at the kit's density, and says what the kit states for the state. The script's
    last dump shows no ticks and the views side by side: it leaves the sample as it found it."""
    kit = load()
    mine = next((s for s in kit["states"] if name(s["id"]) == script), None)
    if mine is None:
        return [f"{script} is no state of the glance kit"]
    wanted_steps = steps(kit, mine)[0]
    if played(script) != wanted_steps:
        return ["the script is not the kit's: run renderer/shell/glance.py --write"]
    if len(dumps) != len(wanted_steps) + 1:
        return [f"{len(dumps)} dumps for {len(wanted_steps)} steps"]
    found = []
    wanted = stated(kit, mine["id"])
    conditions = {c["id"]: c for c in kit["conditions"]}
    for frame in (f for f in frames(kit) if f["state"] == mine["id"]):
        dump = dumps[frame["dump"]]
        if dump.get("do") != f"wait {kit['wait_ms']} ms":
            found.append(f"{frame['id']}: its dump is of {dump.get('do')!r}, not its wait")
            continue
        shown, said = arm(dump), truth(dump)
        if shown["family"] != frame["family"]:
            found.append(f"{frame['id']}: the family shown is {shown['family']!r}")
        held = frame["condition"] if frame["condition"] in SIMULATIONS else ""
        if shown["simulating"] != held:
            found.append(f"{frame['id']}: the simulation held is {shown['simulating']!r}, not {held!r}")
        if shown["high_contrast"] is not (frame["condition"] == "high-contrast"):
            found.append(f"{frame['id']}: high contrast reads {shown['high_contrast']!r}")
        if shown["density"] != kit["density"]:
            found.append(f"{frame['id']}: the density is {shown['density']!r}, not {kit['density']!r}")
        ticks = TICKS if conditions[frame["condition"]].get("arm") == RAIL_TICKS else []
        if shown["ticks"] != ticks:
            found.append(f"{frame['id']}: the rail's ticks stand before the cells at {shown['ticks']!r}, not {ticks!r}")
        pair = conditions[frame["condition"]].get("pair", PAIRS[0])
        if shown["pair"] != pair:
            found.append(f"{frame['id']}: the pair is {shown['pair']!r}, not {pair!r}")
        for question, value in said.items():
            if value != wanted[question]:
                found.append(f"{frame['id']}: {question} reads {value!r}; the kit states {wanted[question]!r}")
    left = arm(dumps[-1])
    if (left["ticks"], left["pair"]) != ([], PAIRS[0]):
        found.append(f"the script leaves the rail's ticks at {left['ticks']!r} and the pair {left['pair']!r}")
    return found


def brief(kit: dict) -> dict:
    """What a screening agent is given with one frame's picture: the questions and the answer forms. It holds no
    truth, no required answer, no state and no file's name."""
    return {"format": "magic600-d03-glance-brief/1",
            "task": "Look at the one picture you were given, once. Answer the six questions from what the picture "
                    "shows. Answer in the form each question names, and use no tool.",
            "questions": [{"id": q["id"], "ask": q["ask"], "answer": q["answer"]} for q in kit["questions"]],
            "reply": "A JSON object with the six question ids as keys. For the locked orbits give a list, empty for "
                     "none."}


def normal(question: str, value) -> object:
    """An answer in one spelling: orbits and positions as the screen spells them, a list as a sorted set, and an
    empty list, "none" and "no" as none."""
    if question == "locked":
        if isinstance(value, str):
            value = [] if value.strip().lower() in ("", "none", "no") else re.split(r"[,\s]+", value.strip())
        return sorted({str(item).strip().upper() for item in value or []})
    text = str(value if value is not None else "").strip()
    if question == "wanted":
        text = re.sub(r"^(at|in)\s+", "", text, flags=re.I)
        return text.lower() if re.fullmatch(r"p\d{4}", text, flags=re.I) else text.capitalize() if text.lower() in ("target", "unset") else text.upper()
    if question in ("working", "next"):
        return "none" if text.lower() in ("", "none", "no") else text.upper()
    return text.capitalize()


def score(kit: dict, answers: dict) -> dict:
    """Answers against the kit's truth: for each frame answered, each question right or wrong; then the share right
    by question, by condition and by family, and over all. An unanswered question is wrong. A frame the kit does not
    list is refused.

    `by_comparison` sets each comparison's two arms side by side (D17): the share right in the frames of the built
    arm (normal) and in the frames of the other arm, counted on the comparison's own questions only, which are the
    ones its instrument answers. It is a count of the answers given, and it decides nothing."""
    listed = {frame["id"]: frame for frame in frames(kit)}
    unknown = sorted(set(answers) - set(listed))
    if unknown:
        raise ValueError(f"not frames of the kit: {', '.join(unknown[:5])}")
    if len(answers) > kit["frame_cap"]:
        raise ValueError(f"more than {kit['frame_cap']} frames")
    rows, tally = [], {}

    def count(key: tuple, right: bool) -> None:
        cell = tally.setdefault(key, [0, 0])
        cell[0] += right
        cell[1] += 1

    for frame_id in sorted(answers):
        frame, given = listed[frame_id], answers[frame_id] or {}
        wanted = stated(kit, frame["state"])
        right = {q: given.get(q) not in (None, "") and normal(q, given[q]) == normal(q, wanted[q]) for q in QUESTIONS}
        rows.append({"frame": frame_id, "right": sum(right.values()), "wrong": [q for q in QUESTIONS if not right[q]]})
        for question, ok in right.items():
            for key in (("all",), ("question", question), ("condition", frame["condition"]), ("family", frame["family"])):
                count(key, ok)
        for comparison in kit.get("comparisons", []):
            if frame["condition"] in (comparison["baseline"], comparison["condition"]):
                for question in comparison["questions"]:
                    count(("comparison", comparison["clause"], frame["condition"]), right[question])

    def share(key: tuple) -> dict:
        right, asked = tally.get(key, (0, 0))
        return {"right": right, "asked": asked, "share": round(right / asked, 3) if asked else None}

    overall = share(("all",))
    card = sorted(kit["card"])
    return {"format": "magic600-d03-glance-score/1", "pass_bar": kit["pass_bar"], "frames": len(rows), **overall,
            "passed": overall["share"] is not None and overall["share"] >= kit["pass_bar"],
            # The owner's card is exactly the card's frames; anything else is a screening.
            "kind": "card" if sorted(answers) == card else "screening",
            "by_question": {q: share(("question", q)) for q in QUESTIONS},
            "by_condition": {c["id"]: share(("condition", c["id"])) for c in kit["conditions"]},
            "by_family": {f: share(("family", f)) for f in kit["families"]},
            "by_comparison": {c["clause"]: {"questions": c["questions"],
                                            "built": share(("comparison", c["clause"], c["baseline"])),
                                            "other": share(("comparison", c["clause"], c["condition"]))}
                              for c in kit.get("comparisons", [])},
            "rows": rows}


# The window scripts' registration, as renderer/shell/d03_e.py passes it on to d02_run.
def expectation(script: str):
    """The expectation d02_run registers under a script's name. d02_run calls it with the run's dumps, its own data and
    the sample state, and with nothing that names the script, so the script's name is bound here."""
    def run(dumps: list[dict], source: dict, state: str | None) -> list[str]:
        return expect(script, dumps)
    run.script = script
    return run


def expectations() -> dict:
    return {name(state["id"]): expectation(name(state["id"])) for state in load()["states"]}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--frames", action="store_true")
    group.add_argument("--brief", action="store_true")
    group.add_argument("--write", action="store_true")
    group.add_argument("--check", action="store_true")
    group.add_argument("--score", type=Path)
    args = parser.parse_args(argv)
    kit = load()
    if args.frames:
        print(json.dumps(frames(kit), indent=1))
    elif args.brief:
        print(json.dumps(brief(kit), indent=1))
    elif args.score:
        print(json.dumps(score(kit, json.loads(args.score.read_text(encoding="utf-8"))), indent=1))
    else:
        stale = []
        for state in kit["states"]:
            path, text = SCRIPTS / (name(state["id"]) + ".json"), script_text(kit, state)
            if args.write:
                path.write_text(text, encoding="utf-8", newline="\n")
            elif not path.is_file() or path.read_text(encoding="utf-8") != text:
                stale.append(path.name)
        extra = sorted(p.name for p in SCRIPTS.glob(PREFIX + "*.json") if p.stem not in {name(s["id"]) for s in kit["states"]})
        if stale or extra:
            print("not the kit's scripts: " + ", ".join(stale + extra))
            return 1
        print(f"{len(kit['states'])} scripts, {len(frames(kit))} frames")
    return 0


if __name__ == "__main__":
    sys.exit(main())
