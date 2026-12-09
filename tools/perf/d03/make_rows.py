"""Write tools/perf/d03/rows.json, the device sitting's rows, from ADR-D03's build framework.

    python -B tools/perf/d03/make_rows.py            write rows.json
    python -B tools/perf/d03/make_rows.py --check    exit 1 when rows.json is not what this file writes

The rows are the two tables of docs/progress/1.0/adr-d03-build-framework.md: section 2's "GS. The gate sitting"
(rows 1 to 11: what runs, the rows it serves, the mark) and section 12.6's "The owner's sitting" (rows 12 on: what
the sitting checks, from). Each row keeps the framework's text verbatim and is cut into parts at verbatim markers
(SPEC below), so that the parts' texts, joined by a space, are the row's text. A part has one kind:

- `scripted`: scripts of renderer/shell/d02_scripts/ that renderer/shell/d02_run.py plays unattended;
- `hand`: the owner looks or acts in a product window that renderer/shell/launch.py opens (WINDOWS below), or in no
  window at all (`windows` empty); `needs` is `input` or `look` (NEEDS and LOOK below: the sitting walks the input
  parts, and the look parts move to K2's wiring round 1, owner, 9 December 2026);
- `gate`: a renderer gate row by the method of renderer/shell/gate_d02.py and tools/perf/d02/gate_row.py;
  `gate_d02_row` names the gate_d02.py row that carries it (null would read missing) and `presentmon_row` its row
  on the PresentMon route (tools/perf/d02/presentmon_gate.py, three cold runs);
- `missing`: the row names a script that is not in the tree. Nothing stands in for it.

A row's kind is its parts' kinds joined by "+".

rows.json also holds `d02_r5`, ADR-D02's open PresentMon reruns that the same sitting runs after the gate rows
(docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md, sections 3 and 4): R5 rows 1 to 3, one scene per gate
row, each on its row of tools/perf/d02/presentmon_gate.py. A scene is `gate` when that row gives section 4's workload
(full detail, twists committed and swept in the window, the camera turning where a view turns with it), and
`missing` with the reason when it does not. `d02_r5_left_out` names R5's rows that the sitting leaves out and why.

Standard library only; it reads the framework and the D02 route's tables and writes one file.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FRAMEWORK = "docs/progress/1.0/adr-d03-build-framework.md"
SCRIPTS = "renderer/shell/d02_scripts"
ROWS = HERE / "rows.json"
FORMAT = "magic600-d03-sitting-rows/1"
KINDS = ("scripted", "hand", "gate", "missing")
# The two tables: (source, heading, header line, the columns after the row number).
TABLES = (
    ("GS", "### GS. The gate sitting", "| Row | What runs | Rows it serves | Mark |", ("text", "from", "mark")),
    ("12.6", "### 12.6 The owner's sitting", "| Row | What the sitting checks | From |", ("text", "from")),
)
# The product windows a hand part opens: renderer/shell/launch.py's flags after `--frame`. A part whose row names no
# flags opens in "sample", the full chrome on sample data on the base puzzle at the project's window size.
WINDOWS = {
    "sample": {"flags": ["--d02", "--sample"], "puzzle": "jumble-off", "resolution": None,
               "says": "--d02 --sample on the base puzzle, the project's window size"},
    "sample-1280": {"flags": ["--d02", "--sample"], "puzzle": "jumble-off", "resolution": "1280x720",
                    "says": "--d02 --sample on the base puzzle at 1280x720"},
    "sample-1600": {"flags": ["--d02", "--sample"], "puzzle": "jumble-off", "resolution": "1600x900",
                    "says": "--d02 --sample on the base puzzle at 1600x900"},
    "sample-1920": {"flags": ["--d02", "--sample"], "puzzle": "jumble-off", "resolution": "1920x1080",
                    "says": "--d02 --sample on the base puzzle at 1920x1080"},
    "live": {"flags": ["--d02"], "puzzle": "jumble-off", "resolution": None,
             "says": "--d02 alone (no sample data) on the base puzzle"},
    "sample-jumble": {"flags": ["--d02", "--sample"], "puzzle": "jumble-on", "resolution": None,
                      "says": "--d02 --sample in a Jumble session"},
    "live-jumble": {"flags": ["--d02"], "puzzle": "jumble-on", "resolution": None,
                    "says": "--d02 alone in a Jumble session (the live Jumble puzzle)"},
    "live-jumble-1280": {"flags": ["--d02"], "puzzle": "jumble-on", "resolution": "1280x720",
                         "says": "--d02 alone in a Jumble session at 1280x720"},
}
GATE_METHOD = ["renderer/shell/gate_d02.py", "tools/perf/d02/gate_row.py"]
# What a hand part needs (the integrator's split, 9 December 2026): "input" when its check depends on real Windows
# input or feel, "look" when an injected script and a screenshot could show what it checks; unclear reads "input".
# The owner decided the same day that the sitting walks the input parts only and that the look parts move to K2's
# wiring round 1, checked there from the capture workflow's screenshots with a Gemini pre-check.
NEEDS = {
    "input": ("the check depends on real Windows input or feel: the mouse, keys, drag, hover, zoom or pan, Esc, "
              "typing, the radial menus, window resizing by hand, the keyboard-only row 2, or the timing of a "
              "response; where it is unclear, a part is input"),
    "look": ("an injected script and a screenshot could show what the check looks at: text, labels, layout, marks, "
             "colours, or the state after a command"),
    "owner": ("owner, 9 December 2026: the sitting's hand phase walks the input parts only; the look parts move to "
              "K2's wiring round 1, checked from the capture workflow's screenshots with a Gemini pre-check"),
    "moved_to": "K2 wiring round 1 (owner, 9 December 2026)",
}
# The hand parts that need only a look ("row.part"); every other hand part needs input.
LOOK = {"14.1", "19.1", "25.1", "27.1", "28.1", "29.1", "30.1", "31.1", "33.1", "36.1", "38.1", "45.1", "48.2",
        "59.1", "60.1", "64.1", "65.1", "66.1", "66.2", "67.1", "70.1", "74.1", "76.1", "77.1", "78.1", "81.1"}


def hand(*windows: str, **extra) -> dict:
    return {"kind": "hand", "windows": list(windows), **extra}


def scripted(*scripts, **extra) -> dict:
    return {"kind": "scripted",
            "scripts": [s if isinstance(s, dict) else {"name": s} for s in scripts], **extra}


def gate(row: str) -> dict:
    """A gate part on gate_d02.py's row `row` (one run, gate_row.py's bars) and on the PresentMon route's row of the
    same name (three cold runs, presentmon_gate.py's bars)."""
    return {"kind": "gate", "gate": {"method": GATE_METHOD, "gate_d02_row": row, "presentmon_row": row}}


S = "sample"
# Row -> its parts in order: (the verbatim text where the part starts, or None for the row's start; the part).
SPEC: dict[int, list[tuple[str | None, dict]]] = {
    1: [(None, {"kind": "missing",
                "missing": "renderer/shell/d02_scripts/ holds no d03-a-history.json, and track A's sidecar "
                           "(renderer/shell/d03_a.py) registers no such script: track A's scripts are d03-a-files, "
                           "d03-a-full-text, d03-a-jump and d03-a-menus"})],
    2: [(None, hand(S, draw=10, note="The runner draws ten commands from the palette's command list and prints "
                                     "them; five minutes, keyboard only."))],
    3: [(None, scripted("d03-b-preview"))],
    4: [(None, scripted("d03-c-base-pick"))],
    5: [(None, scripted("d03-c-hopf-anchors"))],
    6: [(None, scripted("d03-c-status"))],
    7: [(None, scripted("d03-c-marks"))],
    8: [(None, scripted("d03-c-fit-1280", "d03-c-fit-2000",
                        note="The framework names d03-c-fit; the tree has one script for each width."))],
    9: [(None, scripted("d03-d-dump"))],
    10: [(None, scripted("d03-d-documents")),
          ("caret state, a drag from the rail",
           hand(S, note="d03-d-documents.json: the caret's state and a drag from the rail have no row a script can "
                        "send; the attended row does them."))],
    11: [(None, gate("D11"))],
    12: [(None, hand(S, "sample-jumble"))],
    13: [(None, hand(S)), ("the frame-rate gate with the pan drawn", gate("D13"))],
    14: [(None, hand("sample-1280", "sample-1600", "sample-1920"))],
    15: [(None, hand(S))],
    16: [(None, hand(S))],
    17: [(None, hand(S))],
    18: [(None, hand(S))],
    19: [(None, hand(S))],
    20: [(None, hand(S))],
    21: [(None, hand(S)), ("and the Grip frame radial's two-key paths", hand("live-jumble"))],
    22: [(None, scripted(*[f"d03-e-glance-s{n}" for n in range(1, 7)])),
          ("Then the owner's two-minute card",
           hand(note="No window: the card's four frames (tools/looklab/data/learn/glance.json, card) are pictures, "
                     "from the capture workflow or from the owner's machine. Answers can be scored with "
                     "python renderer/shell/glance.py --score FILE."))],
    23: [(None, hand(S, before_open=True,
                     note="Shown before the walkthrough's first window opens: time that window's start."))],
    24: [(None, gate("D24"))],
    25: [(None, hand(S))],
    26: [(None, hand(S))],
    27: [(None, hand(S, note="Take a sample file away only from this window's own run folder or a copy; never "
                             "from the product build, whose parts launch.py checks at every launch."))],
    28: [(None, hand(S))],
    29: [(None, hand(S))],
    30: [(None, hand("sample-1280"))],
    31: [(None, hand(S))],
    32: [(None, hand(S))],
    33: [(None, hand(S))],
    34: [(None, hand(S))],
    35: [(None, hand(S)),
          ("the D02 gate scripts `preview` and `nu-band`",
           scripted("preview", {"name": "nu-band", "state": "nu-c0"},
                    note="D02 scripts, played by d02_run.py like the d03 scripts; nu-band runs on nu-c0 as its "
                         "expectation requires."))],
    36: [(None, hand(S))],
    37: [(None, hand("sample-1280"))],
    38: [(None, hand(S))],
    39: [(None, hand("live-jumble-1280"))],
    40: [(None, hand("sample-jumble"))],
    41: [(None, hand(S))],
    42: [(None, hand("sample-1280"))],
    43: [(None, hand("live")), ("With `--sample`: bind a key", hand(S))],
    44: [(None, scripted("d03-c-click-rule", "d03-c-click-rule-base")),
          ("Then by hand on each puzzle", hand("live", "live-jumble"))],
    45: [(None, hand(S))],
    46: [(None, scripted("d03-c-presets")),
          ("Then by hand with `--d02 --sample`", hand(S)),
          ("with `--d02` alone on the base puzzle", hand("live", "live-jumble"))],
    47: [(None, hand(S))],
    48: [(None, hand(S)), ("In a Jumble session both rows read unavailable", hand("live-jumble"))],
    49: [(None, hand(S)), ("With `--d02` and no `--sample`, stage a preview", hand("live"))],
    50: [(None, hand("live", "live-jumble"))],
    51: [(None, hand("live")), ("Do the same on Local with `--sample`", hand(S))],
    52: [(None, hand(S)), ("Repeat the hold with `--d02` and no `--sample`", hand("live"))],
    53: [(None, hand(S))],
    54: [(None, hand(S))],
    55: [(None, hand(S))],
    56: [(None, hand(S))],
    57: [(None, hand(S))],
    58: [(None, hand(S)), ("Start again without `--sample`", hand("live"))],
    59: [(None, hand(S))],
    60: [(None, hand(S))],
    61: [(None, hand(S))],
    62: [(None, hand(S))],
    63: [(None, hand(S))],
    64: [(None, hand(S))],
    65: [(None, hand(S))],
    66: [(None, hand(S)), ("With a Jumble sample state bound", hand("sample-jumble"))],
    67: [(None, hand(S))],
    68: [(None, hand(S))],
    69: [(None, hand(S))],
    70: [(None, hand(S))],
    71: [(None, hand(S))],
    72: [(None, hand(S))],
    73: [(None, hand(S))],
    74: [(None, hand("sample-1280", note="A window narrower than 1440 px: the runner opens it at 1280x720."))],
    75: [(None, hand(S))],
    76: [(None, hand(S))],
    77: [(None, hand(play=[f"d03-e-glance-s{n}" for n in range(1, 7)],
                      note="No window of its own: the capture workflow's pictures, or w to watch a glance script "
                           "play (d02_run.py)."))],
    78: [(None, hand(S))],
    79: [(None, hand(S))],
    80: [(None, hand(S))],
    81: [(None, hand(S))],
    82: [(None, hand(S))],
    83: [(None, hand(S))],
    84: [(None, hand(S))],
}


R5 = "docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md"
# R5 rows 1 to 3 (its section 3): scene -> (its row on the PresentMon route, tools/perf/d02/presentmon_gate.py ROWS;
# the R5 rows it serves; whether one of its views turns with the camera: the Hopf rings, ADR-D02.9).
D02_R5_SCENES = (("G4", "G4", (2,), False), ("G5", "G5S", (2,), False), ("G6", "G6", (1,), False),
                 ("G7", "G7T", (3,), True), ("G10", "G10S", (2,), False), ("G11", "G11S", (1, 2), False))
D02_R5_LEFT_OUT = (
    {"r5_row": 4, "scenes": ["G1", "G9", "G8", "RPI79"],
     "reason": "blocked: D02-18, the contact tint lost on adoption, is still open in K2. RPI79, the advertised "
               "combination of views in one run (section 4, item 5), carries the same tint and its adoption check, so "
               "it waits with row 4"},
    {"r5_row": 5, "scenes": [],
     "reason": "no geometry: the exposed-face tint has no geometry and no gate row yet (J10)"},
)
# Section 4's method, as tools/perf/d02/presentmon_run.py carries it out (tools/perf/c9/runbook.py's 192 s trace).
D02_R5_METHOD = {
    "runs": 3, "trace_s": 192, "warmup_s": 12, "window_s": 180,
    "run": "python -B tools/perf/d02/presentmon_run.py run --row ROW --runs 1 --declare overclock=... "
           "--declare frame_generation=... --foreground --build BUILD --out-root OUT, once per cold run, each after "
           "the quiet-machine wait",
    "score": "python -B tools/perf/d02/presentmon_gate.py --row ROW RUN1 RUN2 RUN3 --out pm-row.json",
    "records": "pm-conditions.json and clocks.csv with each run (the gate's conditions and the build identity), "
               "PresentMon's capture, pm-row.json with the verdict"}
# A step outside the repeat block that draws less than full detail: a piece filter, a hide, the Local hide.
NOT_FULL_DETAIL = ("filter.", "hide", "view.local")


def scene_workload(route: dict, script: dict, turns_with_camera: bool) -> list[str]:
    """What section 4's workload misses in a scene's route row and script; empty when it has it all."""
    steps = script.get("steps") or []
    block = next((step["repeat"]["steps"] for step in steps if isinstance(step, dict) and "repeat" in step), [])
    before = [step for step in steps if isinstance(step, dict) and "repeat" not in step]
    problems = []
    said = [str(step.get("command", "")) + " " + str(step.get("text", "")) for step in before + block]
    if any(word in text.lower() for text in said for word in NOT_FULL_DETAIL):
        problems.append("a step filters or hides pieces: not full detail")
    if not route.get("sweeps") or not any("chord" in step for step in block):
        problems.append("no twist is committed and swept in the window")
    if turns_with_camera and (not route.get("turns") or not any("drag" in step for step in block)):
        problems.append("a view turns with the camera, and the camera does not turn")
    return problems


def d02_scenes(routes: dict, scripts: Path = ROOT / SCRIPTS) -> list[dict]:
    scenes = []
    for scene, row, r5_rows, turns_with_camera in D02_R5_SCENES:
        route = routes.get(row)
        if route is None:
            scenes.append({"scene": scene, "route_row": row, "r5_rows": list(r5_rows), "kind": "missing",
                           "missing": f"tools/perf/d02/presentmon_gate.py has no row {row}"})
            continue
        path = scripts / f"{route['script']}.json"
        script = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None
        problems = (scene_workload(route, script, turns_with_camera) if script is not None
                    else [f"no script {route['script']} in {SCRIPTS}"])
        entry = {"scene": scene, "route_row": row, "r5_rows": list(r5_rows), "script": route["script"],
                 "state": route["state"], "panes": route["panes"], "sweeps": route["sweeps"], "turns": route["turns"],
                 "turns_with_camera": turns_with_camera, "text": route["views"],
                 "kind": "missing" if problems else "gate"}
        if problems:
            entry["missing"] = "; ".join(problems)
        scenes.append(entry)
    return scenes


def routes() -> dict:
    sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
    import presentmon_gate  # noqa: E402  (tools/perf/d02: the PresentMon route's rows)
    return presentmon_gate.ROWS


def cells(line: str) -> list[str]:
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def parse(text: str) -> list[dict]:
    """The rows of the framework's two tables, in table order, with their cells verbatim."""
    lines = text.splitlines()
    rows: list[dict] = []
    for source, heading, header, columns in TABLES:
        if lines.count(heading) != 1:
            raise ValueError(f"the framework has not exactly one heading {heading!r}")
        at = lines.index(heading)
        start = next((i for i in range(at, len(lines)) if lines[i] == header), None)
        if start is None:
            raise ValueError(f"no table {header!r} under {heading!r}")
        for line in lines[start + 2:]:
            if not line.startswith("|"):
                break
            row, *rest = cells(line)
            if not row.isdigit():
                continue  # "1 to 11" in 12.6 points back to GS
            if len(rest) != len(columns):
                raise ValueError(f"row {row} of {source} has {len(rest)} cells after its number, not {len(columns)}")
            rows.append({"row": int(row), "source": source, **dict(zip(columns, rest))})
    return rows


def split(text: str, spec: list[tuple[str | None, dict]], row: int) -> list[dict]:
    """The row's parts: each part's text runs from its marker to the next one's."""
    starts = []
    for marker, _ in spec:
        if marker is None:
            starts.append(0)
            continue
        if text.count(marker) != 1:
            raise ValueError(f"row {row}: the marker {marker!r} is not in its text exactly once")
        starts.append(text.index(marker))
    if starts[0] != 0 or starts != sorted(starts) or len(set(starts)) != len(starts):
        raise ValueError(f"row {row}: the markers are out of order")
    parts = []
    for index, (begin, (_, part)) in enumerate(zip(starts, spec)):
        end = starts[index + 1] if index + 1 < len(starts) else len(text)
        parts.append({"id": index + 1, "text": text[begin:end].strip(), **part})
    return parts


def build(rows: list[dict], scripts: Path = ROOT / SCRIPTS, route_rows: dict | None = None) -> dict:
    numbers = [row["row"] for row in rows]
    if numbers != sorted(set(numbers)) or set(numbers) != set(SPEC):
        raise ValueError(f"the framework's rows {numbers} are not SPEC's rows 1 to {max(SPEC)}")
    route_rows = routes() if route_rows is None else route_rows
    hands = {f"{row['row']}.{part['id']}" for row in rows for part in split(row["text"], SPEC[row["row"]], row["row"])
             if part["kind"] == "hand"}
    if LOOK - hands:
        raise ValueError(f"LOOK names parts that are not hand parts: {sorted(LOOK - hands)}")
    out = []
    for row in rows:
        parts = split(row["text"], SPEC[row["row"]], row["row"])
        for part in parts:
            if part["kind"] == "hand":
                part["needs"] = "look" if f"{row['row']}.{part['id']}" in LOOK else "input"
            if part["kind"] == "gate":
                named = part["gate"]["gate_d02_row"]
                if not (scripts / f"gate-{named.lower()}.json").is_file():
                    raise ValueError(f"row {row['row']}: no gate script gate-{named.lower()} in {SCRIPTS}")
                if part["gate"]["presentmon_row"] not in route_rows:
                    raise ValueError(f"row {row['row']}: presentmon_gate.py has no row {part['gate']['presentmon_row']}")
            for script in part.get("scripts", []):
                if not (scripts / f"{script['name']}.json").is_file():
                    raise ValueError(f"row {row['row']}: no script {script['name']} in {SCRIPTS}")
            for window in part.get("windows", []):
                if window not in WINDOWS:
                    raise ValueError(f"row {row['row']}: no window {window}")
            for script in part.get("play", []):
                if not (scripts / f"{script}.json").is_file():
                    raise ValueError(f"row {row['row']}: no script {script} in {SCRIPTS}")
        kinds = []
        for part in parts:
            if part["kind"] not in kinds:
                kinds.append(part["kind"])
        out.append({**row, "kind": "+".join(kinds), "parts": parts})
    return {"format": FORMAT,
            "generated_by": "tools/perf/d03/make_rows.py",
            "framework": FRAMEWORK,
            "sources": {"GS": "section 2, \"GS. The gate sitting\": text = What runs, from = Rows it serves, mark",
                        "12.6": "section 12.6, \"The owner's sitting\": text = What the sitting checks, from = From"},
            "kinds": list(KINDS),
            "needs": NEEDS,
            "windows": WINDOWS,
            "rows": out,
            "d02_r5": {"source": R5 + ", sections 3 and 4", "method": D02_R5_METHOD,
                       "scenes": d02_scenes(route_rows, scripts),
                       "left_out": list(D02_R5_LEFT_OUT)}}


def render(record: dict) -> str:
    return json.dumps(record, indent=1, ensure_ascii=False) + "\n"


def expected() -> str:
    return render(build(parse((ROOT / FRAMEWORK).read_text(encoding="utf-8"))))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="exit 1 when rows.json is not current")
    args = parser.parse_args(argv)
    try:
        text = expected()
    except (OSError, ValueError) as error:
        print(f"make_rows: {error}")
        return 2
    if args.check:
        current = ROWS.read_text(encoding="utf-8") if ROWS.is_file() else ""
        if current != text:
            print("make_rows: tools/perf/d03/rows.json is not current; run python -B tools/perf/d03/make_rows.py")
            return 1
        print("make_rows: rows.json is current")
        return 0
    ROWS.write_text(text, encoding="utf-8", newline="\n")
    print(f"make_rows: wrote tools/perf/d03/rows.json ({len(json.loads(text)['rows'])} rows)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
