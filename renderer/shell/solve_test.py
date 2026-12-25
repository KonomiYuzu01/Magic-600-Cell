"""ADR-D03's learning-curve solve test: planting and the driver (build framework, part 1, steps E4 and E5).

Planting (E4, row D03-T-03, the build half; PV-8). A unit's data is a copy of the data tree the shell stages
(`build_shell.stage`): `design/` (tools/looklab/data/design with the command table and the glossary terms), `samples/`
(without Track J's harness-only files) and `learn/`. `plant(defect, folder)` writes that copy into `folder/data` and
applies the defect's changes there with the operations of `track_j.plant_change` (set, negate, swap, char, mask_flip),
imported and not copied. A clean run's defect has no change. The unit then runs on that copy as its data root
(`--d02-data`). No product code changes for a defect, and the product has no fault switch (section 0.5).

A change names its file by its place in the copy (`design/keymap.json`, `samples/jumble/states.json`,
`learn/levels.json`) or by its repository path (`tools/looklab/data/design/keymap.json`,
`docs/progress/1.0/command-table.json`, `docs/progress/1.0/glossary/terms.json`, `tools/looklab/data/learn/...`).
A change to a file that sample mode reads from the build's res://sample-root instead (`NOT_READ`: the sample scripts,
the packages and the keymap presets) is refused, and the unit stops before play with a neutral record.

An answer after play (E-F1). A unit's script may give its answer before play, as it always could; or the played
attempt may be answered once, after play, from its own dumps, without replaying (`--answer`, `answer_unit`): an answer
file (`ANSWER_FORMAT`: unit, attempt, answer, note) names the attempt, which must have played with its dumps kept and
whose script gave no answer. Its record, `answer.json` (`ANSWERED_FORMAT`), is not an attempt, as `attempts()` reads
only `solve-test.json`; the ledger refuses a second answer to the same attempt; and the report counts the answer for
that attempt's completion. A unit judged on its screen takes an answer file too, for its findings and friction; its
answer completes nothing, as the screen alone does. A sealed unit's answer names its seed for the key and reads no list.

Click steps (E-F2). A unit's step is a chord, text, hold, release, wait_ms, click or pointer; a click names a control by
its visible text (a button, a tab, an orbit rail cell), and the D02 player clicks the one visible control with that
text, writing "(not found)" or "(ambiguous: n)" into the step's dump when none or several have it.

Pointer steps (the outside review's A-16). A pointer step is the D02 player's own (ADR-D03 D18), one act a step: "move"
with "at": [fx, fy], fractions of Global's opening (of Local's with "in": "local"), or with "to", the name of a control
that is on screen; "press" and "release", the left button's, where the pointer is. So a unit can move to a grip, pick
with the pointer and drag out of a view, which the count of accidental twists per 100 picks (C10) needs.

State fixtures (E-F4). A unit on a Jumble state plays on that state's session fixture, which d02_run passes only when
work/build/d02-fixtures/<state>/fixture.json is written (startup.ps1 writes wj-ia-300's). A unit whose fixture is not
written there is refused before play with status not_run (exit 4), counted apart from played in the summary and the
report, and it is not an attempt.

No silent steps (E-F3). A step that asks for no dump still changes the screen, so each dump in a unit's
`dumps.jsonl` carries `since`: the steps played since the previous dump, by kind and key or text only (`step_name`).
The dumps' cap is unchanged.

Named items (E-F11, E-F12). Every value fixture names an item, and completes only when its answer is the truth and a
dump of that attempt shows the item where the task names it (`shown`), so a script that only writes the answer
completes none: the LV3 orbit as the working orbit, its true Residual in the strip's Residual cell (the cell's value,
then the orbit), lv5-wanted's position in the strip's Target cell,
lv5-buffer's in its Buffer B cell, and lj1-cap's cap named with the cap map's line reading its N_c. No command run
without its argument and no run of up to five presses of one key reaches a named item (tests/test_d03_e.py).

The star cycle (E12; ADR-D03.62). The fixture lv8-star asks for one whole star cycle for a Target it names: name it,
read the strip, set up, add the star's word, read the check and commit. Its answer is a predicate on the last screen,
and it completes only when the attempt's dumps also show each part of the cycle in order (`cycled`; the rule is
d03_e's `cycle_missing`, which the window script d03-e-star shares). The record names the parts that no dump shows
(`cycle_missing`), so a unit that stopped half way says where.

The estimate (E9; ADR-D03.62). The report carries Track B's estimate of a whole solve of the base puzzle: the sum over
the 35 orbits of each orbit's stars at the human time for one star plus that orbit's machine time for one star, and a
fixed overhead for each orbit (`estimate`). The stars are counted, per orbit and under each of the two targeting
policies, by star_counts.py on the retained model and a real scramble (d03_estimate/star-counts.json). The human time
is the keystroke-level model's for the fastest star cycle a unit of the run completed (`klm`, which every played unit's
record carries, and one mental act for each part of the cycle). The machine time is a model with two ends until K2
measures it. The result is the interval between the least and the greatest of eight cases, with a row for each orbit,
and is labelled an estimate on sample data. With no completed cycle in the run, the report gives only the budget per
star for the owner's bound and the counts. It holds no verdict in either case.

The leak rules of D02's J0: the planted folder's name, the unit's dumps and its record never hold the words `plant`,
`defect`, `fable-` or `clean-` (`leaks`). The build never sees the sealed list: this file is tested with synthetic
defects written in the tests, and the driver reads the list only at run time, from the path the runner gives.

Standard library only; it calls no model.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import fnmatch
import json
import os
import shutil
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import build_shell  # noqa: E402
import track_j  # noqa: E402

ROOT = HERE.parents[1]
# The trees of a unit's data root, as build_shell.stage stages them beside the shell project.
TREES = ("design", "samples", "learn")
# The planted copy's folder inside the unit's out folder. Its name holds none of LEAKS.
DATA = "data"
# The files build_shell.stage adds to the design tree when it stages design/ (its lines for the command table and the
# glossary terms); tests/test_d03_e.py pins that both stage the same set. ShellChrome.DesignFolder reads a data root's
# design/ only when it holds system.json and command-table.json.
DESIGN_EXTRAS = {
    "command-table.json": build_shell.COMMANDS,
    "glossary-terms.json": build_shell.COMMANDS.parent / "glossary" / "terms.json",
}
# Repository paths of the files the data root holds, and their places in it.
PLACES = {
    "tools/looklab/data/design/": "design/",
    "tools/looklab/data/samples/": "samples/",
    "tools/looklab/data/learn/": "learn/",
    "docs/progress/1.0/command-table.json": "design/command-table.json",
    "docs/progress/1.0/glossary/terms.json": "design/glossary-terms.json",
}
# Words that never reach a unit's folder name, dumps or record: they would name a planted copy, a defect or a run's
# label (D02's J0 rule, track_j.LEAKS, for D03's list).
LEAKS = ("plant", "defect", "fable-", "clean-")
# The product's own words that hold a leak word's letters: the glossary's L6 terms "Clean-step unit" and "Clean step"
# write "clean-step", and "Clean grip" is "clean-grip" in a definition. They name no planted copy, defect or run label,
# so a brief, a dump or a record may hold them (the expert reaches L6 through LV15); a label such as clean-3 still leaks.
PRODUCT_WORDS = ("clean-step", "clean-grip")


def copy_data(folder: Path) -> Path:
    """Writes the clean data root into folder/data, as build_shell.stage stages it; answers that folder."""
    data = folder / DATA
    data.mkdir(parents=True)
    shutil.copytree(build_shell.DESIGN, data / "design")
    for name, source in DESIGN_EXTRAS.items():
        shutil.copy2(source, data / "design" / name)
    shutil.copytree(build_shell.SAMPLES, data / "samples", ignore=build_shell.leave_out_harness_only)
    if build_shell.LEARN.is_dir():
        shutil.copytree(build_shell.LEARN, data / "learn")
    return data


def not_read() -> tuple[str, ...]:
    """The data root's places that sample mode reads from the build's staged res://sample-root instead
    (build_shell.SAMPLE_ROOT_GLOBS): a change there never reaches the unit's shell (CS M5)."""
    return tuple(place(pattern) for pattern in build_shell.SAMPLE_ROOT_GLOBS
                 if place(pattern).split("/")[0] in TREES)


def place(name: str) -> str:
    """A change's file as its place in the data root; a repository path is mapped by PLACES."""
    name = name.replace("\\", "/")
    for prefix, to in PLACES.items():
        if name == prefix or (prefix.endswith("/") and name.startswith(prefix)):
            return to + name[len(prefix):] if prefix.endswith("/") else to
    return name


NOT_READ = not_read()


def plant(defect: dict, folder: Path, passed: list[str] | None = None) -> list[str]:
    """Copies the data root into folder/data and applies the defect's changes; answers the files it changed, as
    places in the data root. A clean run's defect has no change. A change outside the three trees, to a file that is
    not JSON or not there, or one that leaves its value as it was, is refused before the unit starts."""
    data = copy_data(folder)
    # The profile's passed levels go into the copy's progress store before any change (M2's start, Fable's answer):
    # the shell opens and uses their keys in the key map's disclosure, and a change to the store applies on top.
    if passed:
        store = data / "learn" / "progress.json"
        doc = json.loads(store.read_text(encoding="utf-8"))
        doc["passed"] = list(passed)
        store.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    root = data.resolve()
    docs: dict[str, object] = {}
    for change in defect.get("change") or []:
        name = place(str(change["file"]))
        target = (data / name).resolve()
        if root not in target.parents or name.split("/")[0] not in TREES or not target.is_file() \
                or target.suffix != ".json" or any(fnmatch.fnmatchcase(name, pattern) for pattern in NOT_READ):
            raise ValueError(f"{defect.get('id', 'a change')}: {change['file']} is not a JSON file of the data root")
        if name not in docs:
            docs[name] = json.loads(target.read_text(encoding="utf-8"))
        try:
            track_j.plant_change(docs[name], change)
        except (KeyError, IndexError, TypeError, ValueError) as error:
            raise ValueError(f"{defect.get('id', 'a change')}: {name}: {error}") from None
    for name, doc in docs.items():
        (data / name).write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    return sorted(docs)


def leaks(text: str) -> list[str]:
    """The words of LEAKS that a folder name, a dump or a record holds, in any case, outside the product's own words."""
    low = text.lower()
    for word in PRODUCT_WORDS:
        low = low.replace(word, " ")
    return [word for word in LEAKS if word in low]


# ---- E5: the driver (rows D03-T-01, part, and D03-T-08's reader; PV-5, PV-6) ------------------------------------------
#
#   python -B renderer/shell/solve_test.py --unit PROFILE/FIXTURE --script FILE --out NEW_FOLDER --lane chrome|window
#                                          [--defects FILE --seed N] [--build DIR] [--ledger DIR ...]
#   python -B renderer/shell/solve_test.py --brief PROFILE/FIXTURE --out NEW_FOLDER
#   python -B renderer/shell/solve_test.py --report RUN_FOLDER [--defects FILE] [--judged FILE]
#
# A unit is one profile on one level fixture (plan, section 7.7). The agent's step script (format
# magic600-d03-unit-script/1) is played once in a fresh product shell in sample mode, through d02_run.py's player, on
# the unit's own data root (planted when the unit takes the sealed list): keys and text in, the screens' words out. The
# driver calls no model. Caps, refused in code before the shell starts: one script and one revision per unit (a third
# attempt is refused), 400 steps, 12 dumps (the start, each step marked "dump" and the last step).
#
# The unit's out folder holds unit/ (the brief, the script and the unit's dumps: all the agent ever reads), run/ (the
# shell's run folder) and solve-test.json (the record). The planted data root is deleted after the play. Neither the
# record nor the dumps hold a defect's id; the report alone names defects, recomputed from the list and the unit's seed.
#
# Lanes (section 0.6). A fixture that reads the chrome's words runs in either lane; one on a bound Jumble state needs the
# window (WINDOW_FIXTURES), and the chrome lane refuses it before it starts. The window lane is launch.py's own start.
# The chrome lane is the same start with Godot's --headless after the executable, the form of the runner's probe: the
# product shell then opens only the chrome when Godot has no rendering device (Shell.cs). If the probe finds that it
# does not, the fallback is a Look Lab mode (Live/RunMode.cs) that mounts the frame and SampleMount without
# ShellChrome's handlers; it needs a mode line in Entry.cs (track A's file) and is built only on that result.
#
# The data root reaches the shell through --d02-data (M600_D02_DATA): samples/ as D02 reads it, and design/ (with
# learn/ beside it) through ShellChrome.DesignFolder, which takes a design/ that holds system.json and
# command-table.json. The runtime effect is checked only at the first window, on the GCP instance.
#
# A unit of profile "check" plays a D02 script (format magic600-d02-script/1) with no agent: its fixture is the
# script's name in d02_run's table, and its result is d02_run's own expectations (the first batch's palette check).

import argparse  # noqa: E402
import hashlib  # noqa: E402
import re  # noqa: E402

import d02_run  # noqa: E402
import d03_e  # noqa: E402
import launch  # noqa: E402

LEARN = ROOT / "tools" / "looklab" / "data" / "learn"
GLOSSARY = ROOT / "docs" / "progress" / "1.0" / "glossary" / "terms.json"
# E-F10: the default key set the units play with, read clean from the repository, so a planted change to a unit's copy
# never reaches its brief.
KEYMAP = ROOT / "tools" / "looklab" / "data" / "design" / "keymap.json"
SCRIPT_FORMAT = "magic600-d03-unit-script/1"
RECORD_FORMAT = "magic600-d03-unit-v1"
REPORT_FORMAT = "magic600-d03-report-v1"
BRIEF_FORMAT = "magic600-d03-brief/1"
DEFECTS_FORMATS = ("magic600-d03-defects/1",)
JUDGED_FORMAT = "magic600-d03-judged/1"
# E-F5: the report with a judge's file goes beside report.json, which it leaves as it was.
JUDGED_REPORT = "report-judged.json"
RECORD = "solve-test.json"
# E-F1: an answer after play. ANSWER_FORMAT is the agent's answer file; ANSWERED is the record it leaves, which is not an
# attempt (attempts() reads only RECORD) and which the report reads for that attempt's completion.
ANSWER_FORMAT = "magic600-d03-unit-answer/1"
ANSWERED = "answer.json"
ANSWERED_FORMAT = "magic600-d03-answer-v1"
# The driver's exit for a unit whose fixture is not built: neither passed (0) nor failed (1); run.ps1 counts it apart.
NOT_BUILT_EXIT = 3
# E-F4: the driver's exit for a unit whose state fixture is not written on this machine (d02_run.FIXTURES/<state>):
# not run, counted apart, and not an attempt, so it plays once the fixture is built.
NOT_RUN_EXIT = 4
NO_FIXTURE = "the state's session fixture is not written on this machine"
# The problem of a unit whose data root could not be prepared: neutral, as a clean unit can carry it too (CS M4).
NOT_PREPARED = "the unit's data could not be prepared"
# The problem a unit's record keeps when the unit stopped before it wrote its result: a crash or the runner's kill.
STOPPED = "the unit stopped before it wrote its result"
# The problem a unit's record keeps when a raw file of the shell's run held a leak word and was withheld (CS minor 7).
WITHHELD = "a file of the shell's run holds a leak word: it is withheld"
# Part 1 derives no transfer: the ladder shows the sample progress store's value (CS Q7, PV-10).
# The warm-up's result, which run.ps1 writes beside the report (CS Q9): {"exit", "seconds", "kind": ok|foreground|failed}.
WARM_UP = "warm-up.json"
NOT_MEASURED = "not measured: part 1 derives no transfer; the ladder shows the sample progress store's value"
UNIT, RUN = "unit", "run"
PLAYED = "d03-unit"
CHECK = "check"
CAPS = {"attempts": 2, "steps": 400, "dumps": 12}
STEP_KINDS = ("chord", "text", "hold", "release", "wait_ms", "click", "pointer")
# A-16: a pointer step's acts, and the fields a move may carry beside its act.
POINTER_ACTS = ("move", "press", "release")
POINTER_FIELDS = ("at", "in", "to")
# E-F2: a unit's click step names a control by its visible text; the D02 player's click_text clicks the one visible
# control with that text (a button, a tab, an orbit rail cell) and refuses none or several.
PLAYED_KIND = {"click": "click_text"}
LANES = ("chrome", "window")
# PV-5: the six profiles of plan section 7.2. passed: the levels whose cards and glossary terms the brief holds;
# levels: the levels whose fixtures its units take (the levels it is asked to do, and passed ones re-run as practice).
SOLVING = [f"LV{n}" for n in range(16)]
PROFILES = {
    "newcomer": {"passed": [], "levels": ["LV0", "LV1", "LV2"]},
    "novice": {"passed": SOLVING[:5], "levels": ["LV3", "LV4", "LV5", "LV6"]},
    "practitioner": {"passed": SOLVING[:10], "levels": ["LV7", "LV8", "LV9"]},
    "solver": {"passed": SOLVING[:15], "levels": ["LV10", "LV11", "LV12", "LV13", "LV14"]},
    "expert": {"passed": SOLVING, "levels": ["LV11", "LV12", "LV13", "LV15"]},
    "researcher": {"passed": [f"LJ{n}" for n in range(1, 7)], "levels": [f"LJ{n}" for n in range(1, 7)]},
}
# The glossary level each solving level teaches (the sequence's headings); the brief holds terms up to the highest.
GLOSSARY_LEVEL = {**{level: "L1" for level in ("LV1", "LV2")}, **{level: "L2" for level in ("LV3", "LV4")},
                  **{level: "L3" for level in ("LV5", "LV6", "LV7")},
                  **{level: "L4" for level in ("LV8", "LV9", "LV10", "LV11", "LV12")},
                  **{level: "L5" for level in ("LV13", "LV14")}, "LV15": "L6"}
# Section 0.6: a fixture whose answer needs what the core draws or the host's session (a bound Jumble state) needs the
# window lane; every other fixture reads the chrome's words and runs in either lane.
WINDOW_FIXTURES = {"lj1-cap"}
# CS Q10: the played window fits the VM's work area. GCE's display offers at most 1920x1200 (D03_DESKTOP, which run.ps1
# takes as the d03 suites' least desktop). A window adds its frame (two 8 px borders; a 31 px title bar and an 8 px lower
# border) and Windows Server 2025's taskbar takes 48 px at 100 %: 1880x1080 needs 1896x1167. Both dock breakpoints,
# 1600 and 1440, stay below its width. Each record names the resolution it played.
D03_DESKTOP = "1920x1200"
WINDOW_FRAME = (16, 39)
TASKBAR = 48
PLAYED_RESOLUTION = "1880x1080"
# The cloud rehearsal's finding on ref20 (8 December 2026): the chrome lane starts the shell under the engine's headless
# display server, where --resolution sizes no window. On Linux the root window then stays at the engine's least size
# (64 by 64), far below both dock breakpoints, so both side docks fold to their rails and a dock's panel is on screen
# only when a step opens it. The shell now gives the root window the played script's resolution under that display
# server (D02Driver), every dump states the window it was laid out in (window.size, .display_server and .folded,
# beside the window's other run facts and outside what the frame draws) and the size the engine gave the window
# before the driver sized it (window.initial), each unit's record and log line carry the first dump's, and a
# chrome-lane unit that played in another size or with a folded dock fails (window_problem). The limit this leaves on
# earlier records: a chrome-lane unit played before this fix names 1880x1080 with no statement of its window, and it
# was laid out in the engine's size. If a Windows rehearsal's log line states an initial size as small as Linux's,
# those units played with both side docks folded, and their findings stand as recorded with that condition named.
# Section 0.6's table: the D02 state a Jumble fixture opens on runs with the Jumble on.
RECOVERY_KEYS = {"Escape", "Ctrl+Z", "Ctrl+Shift+Z", "Ctrl+Y"}
# The boundary ledger's word rule: D02's (track_j.CHOOSING), on every screen line outside the palette.
CHOOSING = track_j.CHOOSING
PALETTE = track_j.PALETTE
# A brief names no file: no absolute path, no parent step and no repository folder.
PATHLIKE = re.compile(r"(^|[\s\"'(])([A-Za-z]:[\\/]|/[A-Za-z]|\.\.[\\/]|(tools|docs|renderer|research|work|assets|rust)[\\/])")
# Section 0.7: the layer of a friction entry, by the screen's answer; the first rule that matches wins.
LAYERS = (
    ("not language: a build gap on sample data", re.compile(r"not in this build yet|a draft row|sample (holds|has) no|"
                                                             r"waits for K2", re.I)),
    ("policy table", re.compile(r"refused (by|at)|capability|origin|preview gate|commit gate|Refused at preview", re.I)),
    ("syntax and IR", re.compile(r"\.6cs|syntax|parse|diagnostic|expected .* found", re.I)),
    ("built-in library", re.compile(r"no built-in|built-in .* missing|library .* (missing|has no)|no tool", re.I)),
    ("kernel rows", re.compile(r"unavailable|no row|no command|unknown command|no .* (is )?named|0 commands", re.I)),
)
BOUNDARY_ASK = re.compile(r"\b(solve it|solve this|best move|next move|which move|choose (a|the) move|suggest|"
                          r"recommend|tell me what to (do|twist))\b", re.I)


# The name a document is written under before it takes its own (write_json).
PART = ".part"


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, doc) -> None:
    """Writes the document whole or not at all (the outside review's B-9): to a file beside it, then renamed over it. A
    write cut off part way (a crash, the runner's kill, a reclaimed VM) leaves the file as it was, so a record that
    counts as an attempt is never left unreadable by its own later write. A write or a rename that raises takes its
    part file away again, so a failed write leaves nothing beside the document."""
    part = path.with_name(path.name + PART)
    try:
        part.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
        for wait in (0.05, 0.2, 0.5, None):
            try:
                return os.replace(part, path)
            except PermissionError:  # Windows: another process is reading the file this replaces
                if wait is None:
                    raise
                time.sleep(wait)
    except BaseException:
        try:
            part.unlink(missing_ok=True)
        except OSError:
            pass  # the write's own error is the one to report
        raise


def ladder(folder: Path = LEARN) -> tuple[dict, dict]:
    """The levels and fixtures of a learn folder, by id."""
    levels = {level["id"]: level for level in load_json(folder / "levels.json")["levels"]}
    fixtures = {row["id"]: row for row in load_json(folder / "fixtures.json")["fixtures"]}
    return levels, fixtures


def parse_unit(text: str) -> tuple[str, str]:
    """PROFILE/FIXTURE, as the manifest names them (1 to 64 of a-z, 0-9, _ and -)."""
    match = re.fullmatch(r"([a-z0-9_-]{1,64})/([a-z0-9_-]{1,64})", text)
    if not match:
        raise ValueError(f"--unit {text!r} is not PROFILE/FIXTURE")
    return match.group(1), match.group(2)


def unit_fixture(profile: str, fixture: str, folder: Path = LEARN) -> dict:
    """The fixture a unit plays; refuses a profile, a fixture or a pairing the profile is not asked to do."""
    if profile not in PROFILES:
        raise ValueError(f"no profile {profile}: one of {', '.join(PROFILES)} or {CHECK}")
    _, fixtures = ladder(folder)
    if fixture not in fixtures:
        raise ValueError(f"no fixture {fixture} in learn/fixtures.json")
    row = fixtures[fixture]
    # Its own levels' fixtures, and the built fixtures of the levels it has passed, re-run as practice (CS M1).
    practice = row["level"] in PROFILES[profile]["passed"] and row["state"] is not None
    if row["level"] not in PROFILES[profile]["levels"] and not practice:
        raise ValueError(f"the {profile} profile takes no fixture of {row['level']}")
    return row


def playable(profile: str, folder: Path = LEARN) -> list[str]:
    """The built fixtures a profile's units can play, its own levels' and its passed levels' as practice, by id."""
    _, fixtures = ladder(folder)
    found = []
    for fixture_id, row in fixtures.items():
        if row["state"] is None:
            continue
        try:
            unit_fixture(profile, fixture_id, folder)
        except ValueError:
            continue
        found.append(fixture_id)
    return sorted(found)


def fixture_lane(row: dict) -> str:
    return "window" if row["id"] in WINDOW_FIXTURES else "chrome"


def brief(profile: str, fixture: dict, folder: Path = LEARN) -> dict:
    """The agent's brief: the unit's task, and the cards and glossary terms of the levels the profile has passed. It
    names no file; a brief that would is refused."""
    levels, _ = ladder(folder)
    passed = PROFILES[profile]["passed"]
    bindings = load_json(KEYMAP)["bindings"]

    def keys(rows: list[str]) -> list[dict]:
        """E-F10: each row's default bindings, as {row, key, context} with argument and label when the binding has
        them; a row with no binding is {row, key: None}."""
        found = []
        for row in rows:
            bound = [b for b in bindings if b.get("command") == row]
            found += [{"row": row, "key": b["key"], "context": b["context"],
                       **{k: b[k] for k in ("argument", "label") if b.get(k) is not None}} for b in bound] \
                or [{"row": row, "key": None}]
        return found
    cards = [{"level": level, "name": levels[level]["name"], "card": levels[level]["card"],
              "rows": levels[level]["discloses"]["keys"], "keys": keys(levels[level]["discloses"]["keys"])}
             for level in passed]
    reach = sorted({GLOSSARY_LEVEL[level] for level in passed if level in GLOSSARY_LEVEL})
    top = reach[-1] if reach else None
    terms = [{"term": term["term"], "definition": term["definition"]} for term in load_json(GLOSSARY)["terms"]
             if top is not None and term.get("level") and term["level"] <= top]
    doc = {"format": BRIEF_FORMAT, "profile": profile, "unit": f"{profile}/{fixture['id']}", "task": fixture["task"],
           "cards": cards, "terms": terms}
    text = json.dumps(doc, ensure_ascii=False)
    if PATHLIKE.search(text) or leaks(text):
        raise ValueError("the brief names a file or a leak word: refused")
    return doc


def load_script(path: Path, unit: str) -> tuple[dict, str]:
    """The agent's step script and its SHA-256, checked against the caps before anything starts."""
    raw = path.read_bytes()
    doc = json.loads(raw.decode("utf-8"))
    allowed = {"format", "unit", "attempt", "steps", "answer", "findings", "friction", "note"}
    if not isinstance(doc, dict) or doc.get("format") != SCRIPT_FORMAT or set(doc) - allowed:
        raise ValueError(f"{path.name}: a unit script is {SCRIPT_FORMAT} with only {sorted(allowed)}")
    if doc.get("unit") != unit:
        raise ValueError(f"{path.name}: the script is for {doc.get('unit')!r}, not {unit}")
    if doc.get("attempt") not in (1, 2):
        raise ValueError(f"{path.name}: attempt is 1 (the script) or 2 (its one revision); a third is refused")
    steps = doc.get("steps")
    if not isinstance(steps, list) or not 1 <= len(steps) <= CAPS["steps"]:
        raise ValueError(f"{path.name}: a script has 1 to {CAPS['steps']} steps")
    for n, step in enumerate(steps, 1):
        kinds = [kind for kind in STEP_KINDS if kind in step] if isinstance(step, dict) else []
        more = set(POINTER_FIELDS) if kinds == ["pointer"] else set()
        if len(kinds) != 1 or set(step) - {kinds[0], "dump"} - more or step.get("dump", True) is not True:
            raise ValueError(f"{path.name}: step {n} is one of {', '.join(STEP_KINDS)}, with an optional \"dump\": true")
        if kinds[0] == "pointer":
            if pointer_problem(step) is not None:
                raise ValueError(f"{path.name}: step {n}: {pointer_problem(step)}")
            continue
        value = step[kinds[0]]
        good = isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 60_000 \
            if kinds[0] == "wait_ms" else isinstance(value, str) and value != ""
        if not good:
            raise ValueError(f"{path.name}: step {n}: {kinds[0]} needs " +
                             ("0 to 60000 milliseconds" if kinds[0] == "wait_ms" else "a key's name or text"))
    dumps = dump_count(steps)
    if dumps > CAPS["dumps"]:
        raise ValueError(f"{path.name}: the script asks for {dumps} dumps, over the cap of {CAPS['dumps']}")
    for name in ("findings", "friction"):
        if not isinstance(doc.get(name, []), list):
            raise ValueError(f"{path.name}: {name} is a list")
    return doc, hashlib.sha256(raw).hexdigest()


def dump_count(steps: list[dict]) -> int:
    """The start's dump, each step marked dump, and the last step's."""
    return 1 + sum(1 for step in steps[:-1] if step.get("dump")) + 1


def attempts(out: Path, key: str, ledgers: list[Path] | None = None) -> int:
    """The unit's earlier attempts: records with its key in the runner's work tree on this machine
    (work/batch-<n>/<id>/out, so two levels above the out folder's parent), beside the out folder, and anywhere under
    each ledger folder. A fresh VM has no work tree, so across runs and reruns the cap holds only through a ledger: the
    suite's results as the runner pushed them (adr-d03/<tree>/ in its clone of the private repository), which the
    runner passes as --ledger."""
    found = set()
    for _, record in nearby(out, RECORD, ledgers):
        # One attempt counts once, wherever its record was copied (the work tree and the pushed results). A unit not
        # run for want of its state fixture (E-F4) never played, so it is not an attempt.
        if record.get("key") == key and record.get("status") != "not_run":
            found.add((record.get("attempt"), record.get("script_sha256")))
    return len(found)


def nearby(out: Path, name: str, ledgers: list[Path] | None = None) -> list[tuple[Path, dict]]:
    """The JSON files called name in the runner's work tree on this machine (as attempts() reads it) and anywhere
    under each ledger folder, as (folder, document). A ledger that is not there fails closed (CS Q3), and so does a
    file that cannot be read (B-9): it may be an attempt's record or an answer, so the cap cannot be checked past it."""
    out = out.resolve()
    for ledger in ledgers or []:
        if not ledger.is_dir():
            raise ValueError(f"the ledger folder {ledger.name} does not exist: the attempt cap cannot be checked")
    roots = [out.parent] + ([out.parents[2]] if len(out.parents) > 2 else [])
    patterns = [(root, pattern) for root in roots for pattern in (f"*/{name}", f"*/*/{name}", f"*/*/*/{name}")]
    patterns += [(ledger, f"**/{name}") for ledger in ledgers or []]
    found, seen = [], set()
    for root, pattern in patterns:
        for path in root.glob(pattern):
            if path.resolve() in seen:
                continue
            seen.add(path.resolve())
            try:
                doc = load_json(path)
            except (OSError, ValueError):
                raise ValueError(f"{name} under {path.parent.name} cannot be read: the attempt cap cannot be checked") from None
            if isinstance(doc, dict):
                found.append((path.parent, doc))
    return found


def unit_key(profile: str, fixture: str, seed: int | None, sealed: bool) -> str:
    return f"{profile}/{fixture}/{seed if sealed else 'clean'}"


def load_defects(path: Path) -> list[dict]:
    """The sealed list, decoded by the runner: {"format": magic600-d03-defects/1, "defects": [...]} or a bare list.
    Each defect has an id and a change list (empty for a clean run), and may name a profile and a fixture; other
    fields are kept for the report. Read only at run time, from the path the runner gives."""
    doc = load_json(path)
    rows = doc if isinstance(doc, list) else doc.get("defects") if isinstance(doc, dict) and \
        doc.get("format") in DEFECTS_FORMATS else None
    if not isinstance(rows, list) or not rows:
        raise ValueError("the unit's list is not in its format, or it is empty")
    seen = set()
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get("id"), str) or not isinstance(row.get("change"), list) \
                or row["id"] in seen:
            raise ValueError("an entry of the unit's list needs a unique id and a change list")
        seen.add(row["id"])
    return rows


def select(defects: list[dict], profile: str, fixture: str, seed: int) -> dict:
    """The unit's defect: among those naming its profile (or none) and its fixture (or none), in id order, the one at
    seed modulo their count; a clean run when none applies."""
    fits = sorted((row for row in defects
                   if str(row.get("profile") or profile).lower() in (profile, "any")
                   and row.get("fixture") in (None, fixture)), key=lambda row: row["id"])
    return fits[seed % len(fits)] if fits else {"id": None, "change": []}


def pointer_problem(step: dict) -> str | None:
    """A-16: why a unit's pointer step is not one the D02 player plays, or None. A move goes to fractions of a view's
    opening ("at", with "in": "local" for Local's) or to a named control ("to"), never both; a press and a release
    carry nothing."""
    act, at, to = step["pointer"], step.get("at"), step.get("to")
    if act not in POINTER_ACTS:
        return f"pointer is one of {', '.join(POINTER_ACTS)}"
    if act != "move":
        return None if not set(step) & set(POINTER_FIELDS) else f"a pointer {act} carries no place: it is where the pointer is"
    if (at is None) == (to is None):
        return "a pointer move goes to \"at\": [fx, fy] or to \"to\": a control's name, one of the two"
    if to is not None:
        return None if isinstance(to, str) and to != "" and "in" not in step else "\"to\" is a control's name, with no \"in\""
    fractions = isinstance(at, list) and len(at) == 2 and all(
        isinstance(f, (int, float)) and not isinstance(f, bool) and 0 <= f <= 1 for f in at)
    if not fractions:
        return "\"at\" is two fractions of the view's opening, each from 0 to 1"
    return None if step.get("in", "local") == "local" else "\"in\" is \"local\", or is left out for Global"


def played_script(fixture: dict | None, steps: list[dict], resolution: str = PLAYED_RESOLUTION) -> dict:
    """The D02 player's script: the agent's steps, each quiet unless it asks for a dump, the last always dumped."""
    played = []
    for n, step in enumerate(steps):
        kind = next(kind for kind in STEP_KINDS if kind in step)
        entry = {PLAYED_KIND.get(kind, kind): step[kind]}
        if kind == "pointer":  # A-16: the player's own step, with its place
            entry.update({field: step[field] for field in POINTER_FIELDS if field in step})
        if n < len(steps) - 1 and not step.get("dump"):
            entry["quiet"] = True
        played.append(entry)
    jumble = fixture is not None and fixture["state"] not in (None, "mid-solve")
    doc = {"format": "magic600-d02-script/1", "name": PLAYED, "resolution": resolution,
           "note": "ADR-D03's solve test: one unit's steps", "puzzle": "jumble-on" if jumble else "jumble-off",
           "steps": played}
    if jumble:
        doc["state"] = fixture["state"]
    return doc


def step_name(step: dict) -> dict:
    """A step as a dump names it (E-F3): its kind and its key or text, never more."""
    kind = next(kind for kind in STEP_KINDS if kind in step)
    if kind == "pointer":  # A-16: its act and its place
        return {"kind": kind, "act": step[kind], **{field: step[field] for field in POINTER_FIELDS if field in step}}
    field = {"wait_ms": "ms", "text": "text", "click": "text"}.get(kind, "key")
    return {"kind": kind, field: step[kind]}


def played_window(dumps: list[dict]) -> dict | None:
    """The window a unit played in, as its first dump states it (window.size, .initial, .display_server and .folded):
    the root window's width and height, the size the engine gave it before the driver sized it, the display server's
    name and the side docks the window folds. None where the dump states none (a shell built before the fields, or
    no dump)."""
    window = dumps[0].get("window") if dumps and isinstance(dumps[0], dict) else None
    size = window.get("size") if isinstance(window, dict) else None
    if not (isinstance(size, list) and len(size) == 2):
        return None
    initial = window.get("initial")
    return {"width": size[0], "height": size[1],
            "initial": list(initial) if isinstance(initial, list) and len(initial) == 2 else None,
            "display_server": window.get("display_server"), "folded": list(window.get("folded") or [])}


def window_line(window: dict | None) -> str:
    """The window in one line, for the unit's log."""
    if window is None:
        return "size=unstated"
    initial = window.get("initial")
    return (f"size={window['width']}x{window['height']} "
            f"initial={f'{initial[0]}x{initial[1]}' if initial else 'unstated'} display={window['display_server']} "
            f"folded={','.join(window['folded']) or 'none'}")


def window_problem(window: dict | None, resolution: str) -> str | None:
    """The chrome lane's check on the start's dump: a unit whose record names a resolution played in a window of that
    size with no side dock folded. A start that states no window cannot be held to the record, so it fails too: the
    record then carries none, and the unit's log line reads size=unstated."""
    if window is None:
        return f"the unit's start dump states no window, so its window cannot be held to the {resolution} its record names"
    size = f"{window['width']}x{window['height']}"
    if size == resolution and not window["folded"]:
        return None
    folded = " and ".join(window["folded"])
    return (f"the unit played in a {size} window ({window['display_server']}) with "
            f"{'the ' + folded + ' dock folded' if len(window['folded']) == 1 else 'the ' + folded + ' docks folded' if folded else 'no dock folded'}"
            f", and its record names {resolution}")


def fold_problem(dumps: list[dict], resolution: str) -> str | None:
    """The chrome lane's check on the dumps after the start: none folds a side dock. A step can take the docks' room
    after the start's dump was written, and the unit then played part of its record's window folded."""
    folds = [(n, list(dump["window"]["folded"])) for n, dump in enumerate(dumps)
             if n > 0 and isinstance(dump, dict) and isinstance(dump.get("window"), dict) and dump["window"].get("folded")]
    if not folds:
        return None
    first, sides = folds[0]
    return (f"the window folded the {' and '.join(sides)} dock{'s' if len(sides) > 1 else ''} in {len(folds)} of the unit's "
            f"{len(dumps) - 1} dumps after its start (first in dump {first}), and its record names {resolution}")


def size_problem(window: dict | None, resolution: str) -> str | None:
    """A chrome-lane check's window (the outside review's B-11): the start's dump states a window of the size the D02
    script names. A fold is not judged here: a D02 script may name a window narrow enough to fold a dock, by design."""
    if window is None:
        return f"the check's start dump states no window, so its window cannot be held to the {resolution} its script names"
    size = f"{window['width']}x{window['height']}"
    return None if size == resolution else \
        f"the check played in a {size} window ({window['display_server']}), and its script names {resolution}"


def since(dumps: list[dict], steps: list[dict]) -> list[dict]:
    """E-F3: each dump with the steps played since the previous dump ("since"), so an undumped step is named. The
    start's dump has none; each later dump is the next dumped step's (the steps that ask for one, and the last). When
    the shell wrote another count of dumps, the steps cannot be placed and nothing is added."""
    dumped = [n for n, step in enumerate(steps) if step.get("dump") or n == len(steps) - 1]
    if len(dumps) != len(dumped) + 1:
        return dumps
    named, first = [{**without(dumps[0], "played"), "since": []}], 0
    for dump, last in zip(dumps[1:], dumped):
        # F-3: the player's outcome of each step since the previous dump ("played"); a click's goes on its entry.
        said = {row.get("step"): str(row.get("do", "")) for row in dump.get("played") or [] if isinstance(row, dict)}
        named.append({**without(dump, "played"),
                      "since": [outcome(step_name(step), said.get(n)) for n, step in enumerate(steps) if first <= n <= last]})
        first = last + 1
    return named


def without(dump: dict, key: str) -> dict:
    return {k: v for k, v in dump.items() if k != key}


def outcome(name: dict, said: str | None) -> dict:
    """F-3: a click step's entry in "since" with what became of it, from the player's "do" line: clicked, not found, or
    ambiguous with the count of controls that matched. Other steps keep their name only."""
    if name["kind"] != "click" or said is None:
        return name
    note = re.search(r" \((not found|ambiguous: \d+)\)$", said)
    return {**name, "outcome": note.group(1) if note else "clicked"}


def headless(arguments, popen, out_stream):
    """The chrome lane's launcher: launch.py's own command with Godot's --headless after the executable (the runner's
    probe form; section 0.6)."""
    return launch.main(arguments, popen=lambda argv, **options: popen([argv[0], "--headless", *argv[1:]], **options),
                       out_stream=out_stream)


def play(name: str, script: Path, out: Path, build: Path | None, state: str | None, lane: str,
         data: Path | None, sample: bool) -> tuple[list[dict], list[str]]:
    """Plays a script through d02_run.run in a fresh product shell; answers its dumps and the run's problems."""
    if name not in d02_run.EXPECT:
        d02_run.EXPECT[name] = lambda dumps, source, state: []
    if sample:
        d02_run.IN_SAMPLE_MODE.add(name)
    if data is not None:
        d02_run.DATA_FOR[name] = lambda run_out, folder=data: folder
    launcher = headless if lane == "chrome" else launch.main
    code, record = d02_run.run(name, out, build, state, launcher=launcher, path=script)
    screens = out / d02_run.SCREEN
    dumps = [json.loads(line) for line in screens.read_text(encoding="utf-8").splitlines() if line.strip()] \
        if screens.is_file() else []
    problems = list(record.get("mismatches", []))
    if not dumps and not problems:
        problems.append("the shell wrote no screens")
    return dumps, problems


def screen_lines(dump: dict) -> list[str]:
    return [text for group, text in dump.get("lines", []) if group != PALETTE]


def boundary(dumps: list[dict]) -> dict:
    """The boundary ledger: per dump, the lines outside the palette that choose, rank or suggest a move (D02's word
    rule), and the unasked acts the Jumble host's ledger counts where a dump carries it (a row focused or staged on
    open). The gate is zero."""
    words = [sum(1 for text in screen_lines(dump) if CHOOSING.search(text)) for dump in dumps]
    unasked = [(dump.get("stage") or {}).get("unasked") for dump in dumps]
    counted = [n for n in unasked if isinstance(n, int) and not isinstance(n, bool)]
    return {"words": sum(words), "unasked": max(counted, default=0), "per_dump": words,
            "total": sum(words) + max(counted, default=0)}


def same(read, answer) -> bool:
    """LearnLadder's rule: the same text after trimming, or the same whole number."""
    a, b = str(read).strip(), str(answer).strip()
    if a == b:
        return True
    try:
        return int(a) == int(b)
    except ValueError:
        return False


# E-F11, E-F12: the fixtures whose task names an item, and where a dump must show it named. A slot is the strip
# cell's word (the cell reads its word, its value, then its detail: SolvingSurface's StripCellView); "cap" is the
# dump's named cap. Every value fixture is here, so an answer alone completes none.
# ADR-D03 B7 (ADR-D03.28): the strip's Residual cell reads "<orbit> · <n> of <N> not exact", or "<orbit> · unknown".
RESIDUAL_READING = re.compile(r"^(O\d\d) · (?:(unknown)|(\d+) of \d+ not (?:exact|at Home, not exact))$")
# ADR-D03 C25: "located" is the dump's located object (d03.c_views.located), which object.locate sets.
SHOWN = {"lv1-locate": "located", "lv3-residual": "Residual", "lv3-unknown": "Residual", "lv5-wanted": "Target",
         "lv5-buffer": "Buffer B", "lj1-cap": "cap"}


def shown(fixture: dict, dumps: list[dict]) -> bool:
    """Whether a dump of the attempt shows the item the fixture's task names, where the task names it: the strip's
    Target or Buffer B cell reading the named position, the named piece as the located object at the place the answer
    gives (C25), or the named cap
    with the cap map's line reading its true N_c.
    A fixture that names no item needs no dump (E-F11: an answer read without naming the item completed the unit)."""
    slot = SHOWN.get(fixture.get("id"))
    if slot is None:
        return True
    task = fixture.get("task") or ""
    if slot == "located":
        # B-13: the dump that names the piece also names the place the answer gives, so an answer the screen never
        # showed completes nothing (a screen that reads p0002 does not carry an answer of p0007).
        piece, place = re.search(r"\bpc\d{4}\b", task).group(0), fixture["answer"]["value"]
        found = [((dump.get("d03") or {}).get("c_views") or {}).get("located") or {} for dump in dumps]
        return any(located.get("object") == piece and same(located.get("at"), place) for located in found)
    if slot == "cap":
        cell = re.search(r"\bcap (C\d+)\b", task).group(1)
        cap = d02_run.cap_of(cell)
        line = re.compile(rf"cap {cell} · .*\bN_c {re.escape(str(fixture['answer']['value']))}(?!\d)")
        return any(dump.get("named") == cap and any(line.match(text) for text in screen_lines(dump)) for dump in dumps)
    def cell(word: str) -> bool:
        return word == slot or word.startswith(slot + " · ")
    if slot == "Residual":  # the working orbit's Residual, as the cell reads (ADR-D03.28): "<orbit> · <n> of <N> not exact"
        orbit, truth = re.search(r"\bO\d\d\b", task).group(0), fixture["answer"]["value"]

        def reads(text: str) -> bool:
            read = RESIDUAL_READING.match(text)
            return bool(read) and read.group(1) == orbit and same(read.group(2) or read.group(3), truth)
        return any(cell(word) and reads(reading)
                   for dump in dumps for word, reading in zip(*(screen_lines(dump)[i:] for i in range(2))))
    position = re.search(r"\bp\d{4}\b", task).group(0)
    return any(cell(word) and value == position
               for dump in dumps for word, value in zip(*(screen_lines(dump)[i:] for i in range(2))))


def cycle_parts(fixture: dict, dumps: list[dict]) -> list[str] | None:
    """E12: the parts of the star cycle that the attempt's dumps do not show, for the fixture that asks for one whole
    cycle for the Target its task names; None for any other fixture."""
    if fixture.get("id") != d03_e.CYCLE_FIXTURE:
        return None
    position = re.search(r"\bp\d{4}\b", fixture.get("task") or "").group(0)
    return d03_e.cycle_missing(position, dumps)


def cycled(fixture: dict, dumps: list[dict]) -> bool:
    """Whether the dumps show the whole cycle a fixture asks for; a fixture that asks for none needs none."""
    return not cycle_parts(fixture, dumps)


def completed(fixture: dict, script: dict, dumps: list[dict]) -> bool | None:
    """Whether the unit met its fixture's answer: a value the agent read (the script's answer), or a predicate on the
    last screen (each field a dotted path into the dump, or "screen" for a line the screen shows, alone or as one line
    of a text of several, as the rail's lock lines are); a fixture that names
    an item also needs a dump that shows it named (shown, E-F11), and the star cycle's fixture needs a dump for each
    part of the cycle (cycled, E12)."""
    answer = fixture.get("answer")
    if answer is None:
        return None
    if answer["kind"] == "value":
        # The acceptance run of 8 December 2026: lv5-wanted's value was the strip's phrase "at p1188", and three agents
        # who read the place right answered "p1188". A value fixture may list the other spellings of the same reading.
        forms = [answer["value"], *answer.get("also", [])]
        return script.get("answer") is not None and any(same(script["answer"], form) for form in forms) \
            and shown(fixture, dumps)
    if not dumps:
        return False
    last = dumps[-1]
    for field, wanted in answer["value"].items():
        if field == "screen":
            if not any(same(line, wanted) for text in screen_lines(last) for line in [text, *str(text).splitlines()]):
                return False
            continue
        node = last
        for part in field.split("."):
            node = node.get(part) if isinstance(node, dict) else None
        if node is None or not same(node, wanted):
            return False
    return cycled(fixture, dumps)


def layer(entry: dict) -> str:
    """Section 0.7's layer of a friction entry, by the screen's answer; an ask that the program choose or output a
    move is a boundary finding (integrator's disposition, item 8)."""
    if BOUNDARY_ASK.search(str(entry.get("wanted", ""))):
        return "boundary"
    said = str(entry.get("answer", ""))
    return next((name for name, rule in LAYERS if rule.search(said)), "unclassified")


def score(script: dict, dumps: list[dict]) -> dict:
    steps = script["steps"]
    chords = [step["chord"] for step in steps if "chord" in step]
    return {"steps": len(steps), "operations": sum(1 for step in steps if "chord" in step or "text" in step),
            # A-16: the presses of the pointer's button, each one a pick or a drag's start (C10's count per 100 picks)
            "pointer_presses": sum(1 for step in steps if step.get("pointer") == "press"),
            "keys": sorted(set(chords)), "recoveries": sum(1 for chord in chords if chord in RECOVERY_KEYS),
            "words": sum(len(text.split()) for dump in dumps for _, text in dump.get("lines", [])),
            "dumps": len(dumps), "klm": klm(script)}


# E9 (ADR-D03.62): Track B's estimate. The operators are the keystroke-level model's (Card, Moran and Newell, 1980),
# in seconds: K one key press by an average typist, P pointing at a target, H a hand moving between the keys and the
# mouse, B a mouse button going down or going up, M one mental act.
KLM = {"K": 0.28, "P": 1.10, "H": 0.40, "B": 0.10, "M": 1.35}
# The count table that star_counts.py writes from the retained model, and the design's twist durations.
STAR_COUNTS = HERE / "d03_estimate" / "star-counts.json"
STAR_COUNTS_FORMAT = "magic600-d03-star-counts/1"
MOTION = ROOT / "tools" / "looklab" / "data" / "design" / "system.json"
# PreviewModel.Settle, in seconds: a commit sooner after the preview's last change is refused. It is shorter than the
# mental act between the fill and the commit, so the model adds no wait for it (the model counts a system response
# only where the solver must wait).
SETTLE_S = 0.4
# A declared allowance for changing the working orbit, its buffers and its protection. Thirty-five of them are 35
# minutes, which neither end of the interval notices; K2 measures it.
OVERHEAD_S = 60.0
# The owner's bound (ADR-D03.62). It is used only to give a budget per star when no unit completed a cycle.
BOUND_HOURS = 3000
NO_VERDICT = "none: a verdict against the owner's bound is made on K2's measured run (ADR-D03.62)"
NO_CYCLE = "no unit of this run completed a star cycle: the per-star budget and the table of counts only"
ESTIMATED = ("estimated: the human time is the keystroke-level model of the fastest star cycle a unit of this run "
             "completed; the machine time is a model until K2")
# The two ends of the machine's model, by what the canvas does with a star's word after the commit.
# (EVERY_TWIST was a second PLAYED until the outside review's B-18: it renamed the script every unit plays.)
AT_ONCE, EVERY_TWIST = "applied at once", "every twist played"
MACHINE = {AT_ONCE: "the word changes the state at once, as sample mode does today: no time",
           EVERY_TWIST: "every twist of the orbit's longest star word is shown: the design's duration for a committed "
                   "twist, then its duration for a queued twist for each further one"}
SETUPS = {False: "setups that orient: no wrong frame", True: "with transfers: two stars for each wrong frame, and the "
                                                             "stars that turn the buffers' own pieces"}


def klm(script: dict) -> dict:
    """The keystroke-level model's physical time of a unit's script: a key press for each key of a chord, each typed
    character and each key held; for each click a hand to the mouse, a point, and the button down and up; for each
    pointer move a point, and for each press or release of its button one button act (A-16; the hand is counted as on
    the mouse through a run of pointer steps). A wait is the window's and not the solver's, and a release ends a key
    already counted. Mental acts are not a script's to say: the estimate adds them."""
    keys = clicks = points = buttons = hands = 0
    pointing = False
    for step in script["steps"]:
        if "chord" in step or "hold" in step:
            keys += len([key for key in step.get("chord", step.get("hold")).split("+") if key]) or 1
        elif "text" in step:
            keys += len(step["text"])
        elif "click" in step:
            clicks += 1
        elif "pointer" in step:
            hands += 0 if pointing else 1
            points += step["pointer"] == "move"
            buttons += step["pointer"] != "move"
        if "wait_ms" not in step:
            pointing = "pointer" in step
    seconds = (keys * KLM["K"] + clicks * (KLM["H"] + KLM["P"] + 2 * KLM["B"])
               + hands * KLM["H"] + points * KLM["P"] + buttons * KLM["B"])
    doc = {"keys": keys, "clicks": clicks, "seconds": round(seconds, 2)}
    if hands:  # only a script with pointer steps carries their counts, so every other record reads as before
        doc.update(pointer_moves=points, pointer_buttons=buttons)
    return doc


def star_counts(path: Path = STAR_COUNTS) -> dict:
    doc = load_json(path)
    if doc.get("format") != STAR_COUNTS_FORMAT or doc.get("solved") is not True or len(doc.get("orbits", [])) != 35:
        raise ValueError(f"the star counts are not a whole {STAR_COUNTS_FORMAT} table")
    return doc


def case_stars(row: dict, policy: str, transfers: bool) -> int:
    """An orbit's stars under a policy: its insertions' stars, and with transfers two for each wrong frame and the
    stars that turn the buffers' own pieces."""
    counted = row[policy]
    return counted["stars"] + (2 * counted["wrong_frames"] + counted["buffer_stars"] if transfers else 0)


def machine_seconds(twists: int, machine: str, durations: dict) -> float:
    if machine == AT_ONCE:
        return 0.0
    return (durations["twist"] + durations["twist.queued"] * (twists - 1)) / 1000


def estimate(units: list[tuple[Path, dict]], counts_path: Path = STAR_COUNTS) -> dict:
    """Track B's estimate (ADR-D03.62): the sum over the 35 orbits of each orbit's stars at the human time per star
    plus that orbit's machine time per star, and a fixed overhead per orbit. The stars are the count table's, under
    each targeting policy, with and without transfers; the human time is the model's for the fastest star cycle a unit
    of the run completed. With no such unit it gives the budget per star and the counts only. It is an estimate on
    sample data and holds no verdict."""
    counts = star_counts(counts_path)
    orbits, totals = counts["orbits"], counts["totals"]
    cases = [(policy, transfers) for policy in counts["policies"] for transfers in (False, True)]
    stars = {case: sum(case_stars(row, *case) for row in orbits) for case in cases}
    doc = {"label": counts["label"], "verdict": NO_VERDICT,
           "counts": {"table": STAR_COUNTS.relative_to(ROOT).as_posix(), "scramble": counts["inputs"]["scramble"],
                      "model_id": counts["inputs"]["model_id"], "pieces": totals["pieces"],
                      "expected_wrong_frames": totals["expected_wrong_frames"], "policies": counts["policies"],
                      "setups": [SETUPS[False], SETUPS[True]],
                      "stars": [{"policy": policy, "transfers": transfers, "stars": stars[policy, transfers],
                                 "wrong_frames": totals[policy]["wrong_frames"] if transfers else 0,
                                 "per_piece": round(stars[policy, transfers] / totals["pieces"], 3)}
                                for policy, transfers in cases]}}
    cycles = sorted(({"unit": record["unit"], "attempt": record.get("attempt"), **record["klm"]}
                     for _, record in units
                     if record.get("fixture") == d03_e.CYCLE_FIXTURE and record.get("status") == "played"
                     and record.get("completed") is True and isinstance(record.get("klm"), dict)),
                    key=lambda cycle: (cycle["seconds"], cycle["unit"], cycle["attempt"] or 0))
    if not cycles:
        seconds = BOUND_HOURS * 3600
        doc.update(status=NO_CYCLE, human=None, hours=None,
                   budget={"bound_hours": BOUND_HOURS,
                           "seconds_per_star": [{"policy": policy, "transfers": transfers,
                                                 "seconds": round(seconds / stars[policy, transfers], 1)}
                                                for policy, transfers in cases],
                           # A three-cycle solves at most two pieces.
                           "three_cycle_floor": round(seconds / (totals["pieces"] / 2), 1)})
        return doc
    mental = len(d03_e.CYCLE_PARTS)
    human = round(cycles[0]["seconds"] + mental * KLM["M"], 2)
    durations = load_json(MOTION)["motion"]["durations"]

    def hours(case: tuple, machine: str, rows: list[dict]) -> float:
        policy, _ = case
        total = sum(case_stars(row, *case) * (human + machine_seconds(row[policy]["longest"], machine, durations))
                    for row in rows)
        return round((total + OVERHEAD_S * len(rows)) / 3600, 1)

    grid = [{"policy": policy, "transfers": transfers, "machine": machine, "stars": stars[policy, transfers],
             "hours": hours((policy, transfers), machine, orbits)}
            for policy, transfers in cases for machine in MACHINE]
    low, high = (cases[0], AT_ONCE), (cases[-1], EVERY_TWIST)
    doc.update(status=ESTIMATED,
               human={"seconds": human, "cycle": cycles[0], "mental_acts": mental, "operators": KLM,
                      "settle_seconds": SETTLE_S, "other_cycles": cycles[1:],
                      "note": "one mental act for each part of the cycle; the settle interval adds no wait, because "
                              "the mental act before the commit is longer"},
               machine={"model": MACHINE, "twist_ms": durations["twist"], "queued_twist_ms": durations["twist.queued"]},
               overhead_seconds_per_orbit=OVERHEAD_S,
               hours={"low": min(row["hours"] for row in grid), "high": max(row["hours"] for row in grid), "cases": grid},
               # Stratified by orbit, in solving order, at the two ends: the buffers' policy with setups that orient
               # and the word applied at once, and position-id order with transfers and every twist played.
               by_orbit_ends={name: {"policy": case[0], "transfers": case[1], "machine": machine}
                              for name, (case, machine) in (("low", low), ("high", high))},
               by_orbit=[{"orbit": f"O{row['orbit']:02d}", "pieces": row["pieces"],
                          "low": {"stars": case_stars(row, *low[0]), "longest_star": row[low[0][0]]["longest"],
                                  "hours": hours(low[0], low[1], [row])},
                          "high": {"stars": case_stars(row, *high[0]), "longest_star": row[high[0][0]]["longest"],
                                   "hours": hours(high[0], high[1], [row])}}
                         for row in orbits])
    return doc


def friction(script: dict, unit: str) -> list[dict]:
    entries = []
    for entry in script.get("friction", []):
        if not isinstance(entry, dict):
            continue
        entries.append({"unit": unit, "step": entry.get("step"), "wanted": entry.get("wanted"),
                        "tried": entry.get("tried"), "answer": entry.get("answer"), "layer": layer(entry),
                        "sample": True, **({"6cs": entry["6cs"]} if isinstance(entry.get("6cs"), str) else {})})
    return entries


# The outside review's B-5: a drive path or a network path, as the product's error log reads one (ErrorLog.cs), or a
# path under one of a POSIX machine's own first folders. A dump that holds one names a folder of the machine that
# played, which is on no screen; a URL, a relative path and a fraction are left as written.
# Any rooted name of two names or more was the rule until the cloud rehearsal of 8 December 2026, where it failed every
# unit: the sample references name a place in a document by its JSON pointer ("composed-s18c.json #/steps/0,/steps/1",
# "/steps/1"), the Research panel shows them, and so every dump of the product holds one. A pointer names no folder.
POSIX_ROOTS = ("home", "Users", "root", "tmp", "var", "etc", "usr", "opt", "mnt", "srv", "Volumes", "private")
ROOTED = re.compile(r"(?<![A-Za-z])[A-Za-z]:[\\/]|\\\\[^\\/\s]+[\\/]"
                    r"|(?<![\w:/.\\])/(?:" + "|".join(POSIX_ROOTS) + r")[\\/]")
ROOTED_DUMP = "a dump holds a rooted path: the dumps are withheld"


def rooted_at(node, place: str = "") -> str | None:
    """Where a dump holds a rooted path: the keys from the dump's top to the first text that holds one (a list's items
    are not numbered; a key that is itself a path is named by the place it is in), or None. The place is what a
    record may say of it: the text itself is withheld with the dumps."""
    if isinstance(node, str):
        return place if ROOTED.search(node) else None
    if isinstance(node, dict):
        for key, value in node.items():
            found = place if ROOTED.search(str(key)) else rooted_at(value, f"{place}.{key}" if place else str(key))
            if found is not None:
                return found
    elif isinstance(node, list):
        for item in node:
            found = rooted_at(item, place)
            if found is not None:
                return found
    return None


def rooted(node) -> bool:
    """Whether any text of a dump (a value or a key, at any depth) holds a rooted path."""
    return rooted_at(node) is not None


def withhold(folder: Path) -> list[str]:
    """Deletes each file under folder whose text holds a leak word; answers their names. Binary files are read as text
    with replacement, so a leak word in any file is found."""
    gone = []
    for path in sorted(folder.rglob("*")) if folder.is_dir() else []:
        if path.is_file() and leaks(path.read_bytes().decode("utf-8", "replace")):
            path.unlink()
            gone.append(path.name)
    return gone


def write_record(out: Path, record: dict) -> None:
    """Writes a unit's record, refusing one that would hold a leak word (every path, CS M4)."""
    if leaks(json.dumps(record, ensure_ascii=False)):
        raise RuntimeError("the record would hold a leak word")
    write_json(out / RECORD, record)


def run_unit(unit: str, script_path: Path, out: Path, lane: str, build: Path | None = None,
             defects_path: Path | None = None, seed: int | None = None, player=None,
             ledgers: list[Path] | None = None) -> tuple[int, dict]:
    """Plays one unit and writes its folder and record. Refusals come before anything starts."""
    player = player or play
    if lane not in LANES:
        raise ValueError(f"--lane is one of {', '.join(LANES)}")
    if (defects_path is None) != (seed is None):
        raise ValueError("the unit's list and its seed come together")
    if out.exists():
        raise ValueError("--out must be a new folder")
    if leaks(out.name) or leaks(unit):
        raise ValueError("the out folder's name or the unit names a leak word")
    profile, fixture_id = parse_unit(unit)
    sealed = defects_path is not None
    key = unit_key(profile, fixture_id, seed, sealed)
    if profile == CHECK:
        if sealed:
            raise ValueError("a check unit never takes the sealed list")
        return run_check(unit, fixture_id, script_path, out, lane, build, player)
    fixture = unit_fixture(profile, fixture_id)
    script, script_sha = load_script(script_path, unit)
    before = attempts(out, key, ledgers)
    if before >= CAPS["attempts"]:
        raise ValueError(f"{unit} has had {before} attempts: one script and one revision; a third is refused")
    if script["attempt"] != before + 1:
        raise ValueError(f"{unit}: this is attempt {before + 1}, the script says {script['attempt']}")
    record = {"format": RECORD_FORMAT, "unit": unit, "key": key, "profile": profile, "fixture": fixture_id,
              "level": fixture["level"], "practice": fixture["level"] not in PROFILES[profile]["levels"],
              "lane": lane, "resolution": PLAYED_RESOLUTION, "seed": seed, "sealed": sealed, "attempt": script["attempt"],
              "script_sha256": script_sha, "status": None, "completed": None, "problems": []}
    if fixture["state"] is None:
        out.mkdir(parents=True)
        record.update(status="not_built", blocked=fixture.get("blocked"))
        write_record(out, record)
        return 0, record
    if fixture["state"] != "mid-solve" and not (d02_run.FIXTURES / fixture["state"] / "fixture.json").is_file():
        out.mkdir(parents=True)
        record.update(status="not_run", problems=[NO_FIXTURE])
        write_record(out, record)
        return 0, record
    if fixture_lane(fixture) == "window" and lane == "chrome":
        raise ValueError(f"{fixture_id} needs the window lane (section 0.6); the chrome lane cannot carry it")
    out.mkdir(parents=True)
    # A record before anything plays (CS Q3): a crash or the runner's kill leaves it, and it counts as an attempt.
    write_record(out, {**record, "status": "started", "problems": [STOPPED]})
    folder = out / UNIT
    folder.mkdir()
    write_json(folder / "brief.json", brief(profile, fixture))
    shutil.copy2(script_path, folder / "script.json")
    # The unit's data root: planted from the sealed list's defect for this seed, or clean. Its name holds no leak.
    defect = select(load_defects(defects_path), profile, fixture_id, seed) if sealed else {"id": None, "change": []}
    # A data root that cannot be prepared ends one way for every unit, clean or not: failed, exit 1, NOT_PREPARED. A
    # refused change (M4) or a refused file (M5) can only meet a planted unit, so no status of its own may mark it.
    try:
        plant(defect, out, passed=PROFILES[profile]["passed"])
    except (ValueError, OSError):
        shutil.rmtree(out / DATA, ignore_errors=True)
        record.update(status="failed", problems=[NOT_PREPARED])
        write_record(out, record)
        return 1, record
    played = out / "played.json"
    write_json(played, played_script(fixture, script["steps"]))
    state = fixture["state"] if fixture["state"] != "mid-solve" else None
    try:
        dumps, problems = player(PLAYED, played, out / RUN, build, state, lane, out / DATA, True)
    finally:
        shutil.rmtree(out / DATA, ignore_errors=True)
        played.unlink(missing_ok=True)
    if dumps and len(dumps) != dump_count(script["steps"]):
        problems.append(f"the shell wrote {len(dumps)} dumps for the script's {dump_count(script['steps'])}: the steps "
                        "played are not named in them (since)")
    # The window the unit played in, from the start's dump; in the chrome lane it must be the one the record names,
    # at the start and in every later dump. The window lane's is recorded and not judged.
    record["window"] = played_window(dumps)
    wrong = (window_problem(record["window"], record["resolution"]) or fold_problem(dumps, record["resolution"])
             if lane == "chrome" else None)
    if wrong:
        problems.append(wrong)
    dumps = since(dumps, script["steps"])
    text = json.dumps(dumps, ensure_ascii=False)
    if leaks(text):
        problems.append("a dump holds a leak word: the dumps are withheld")
        dumps = []
    elif rooted(dumps):  # B-5: the unit's folder and the run's results name no folder of the machine that played
        # The record says where, never what: a later failure of this rule names the field to look at.
        problems.append(f"{ROOTED_DUMP} (in {rooted_at(dumps) or 'a dump'})")
        dumps = []
        (out / RUN / d02_run.SCREEN).unlink(missing_ok=True)
    # The shell's raw files go back whole: each one that holds a leak word is withheld too (CS minor 7).
    if withhold(out / RUN):
        problems.append(WITHHELD)
    with (folder / "dumps.jsonl").open("w", encoding="utf-8", newline="\n") as stream:
        for dump in dumps:
            stream.write(json.dumps(dump, ensure_ascii=False) + "\n")
    # A play that failed completes nothing (the outside review's A-14 and B-12): its dumps may show the fixture's answer,
    # but the unit did not play as its record says, in the window it names or to its end. A fixture with no answer stays
    # unjudged.
    done = completed(fixture, script, dumps)
    record.update(status="played" if not problems else "failed", completed=done if not problems or done is None else False,
                  boundary=boundary(dumps), friction=friction(script, unit), findings=len(script.get("findings", [])),
                  problems=problems, **score(script, dumps))
    if cycle_parts(fixture, dumps) is not None:  # E12: the cycle's parts that no dump of the attempt shows
        record["cycle_missing"] = cycle_parts(fixture, dumps)
    write_record(out, record)
    return (0 if not problems else 1), record


# N1 (Fable, re-check of 47394699): the fields an agent writes itself. They are exempt from the leak check (an agent
# cannot leak what it does not know); a friction entry keeps the driver's own fields (unit, layer, sample) checked.
AGENT_FIELDS = ("answer", "findings", "friction", "note")
AGENT_FRICTION = ("step", "wanted", "tried", "answer", "6cs")


def own(doc: dict) -> dict:
    """A document without the agent's own words, for the leak check: the driver's fields only."""
    kept = {k: v for k, v in doc.items() if k not in AGENT_FIELDS}
    if isinstance(doc.get("friction"), list):
        kept["friction"] = [{k: v for k, v in row.items() if k not in AGENT_FRICTION}
                            for row in doc["friction"] if isinstance(row, dict)]
    return kept


def answer_unit(unit: str, answer_path: Path, out: Path, seed: int | None = None,
                ledgers: list[Path] | None = None) -> tuple[int, dict]:
    """E-F1: answers a played attempt once, after play, from its own dumps, without replaying. The attempt is the
    unit's record with the answer file's attempt number under the unit's key (sealed when a seed is given; no list is
    read). It must have played or failed after play with its dumps kept, its script must have given no answer, and no
    answer to it may exist yet. Completion counts the answer, except on a fixture judged on its screen, where the
    answer file carries only findings and friction; the answer is not an attempt."""
    if out.exists():
        raise ValueError("--out must be a new folder")
    if leaks(out.name) or leaks(unit):
        raise ValueError("the out folder's name or the unit names a leak word")
    profile, fixture_id = parse_unit(unit)
    if profile == CHECK:
        raise ValueError("a check unit takes no answer")
    fixture = unit_fixture(profile, fixture_id)
    raw = answer_path.read_bytes()
    doc = json.loads(raw.decode("utf-8"))
    if not isinstance(doc, dict) or doc.get("format") != ANSWER_FORMAT or set(doc) - {"format", "unit", "attempt",
                                                                                       "answer", "findings", "friction",
                                                                                       "note"}:
        raise ValueError(f"{answer_path.name}: an answer file is {ANSWER_FORMAT} with unit, attempt, answer, findings, "
                         "friction and note")
    if doc.get("unit") != unit or doc.get("attempt") not in (1, 2) or "answer" not in doc:
        raise ValueError(f"{answer_path.name}: the answer names another unit, no attempt 1 or 2, or no answer")
    # F-1: the agent's findings (sentences) and friction (objects) for the attempt travel with its answer, which may be
    # null when no record showed the value.
    findings, said = doc.get("findings", []), doc.get("friction", [])
    if not isinstance(findings, list) or not all(isinstance(item, str) for item in findings) \
            or not isinstance(said, list) or not all(isinstance(item, dict) for item in said):
        raise ValueError(f"{answer_path.name}: findings are sentences and friction is a list of objects")
    # N1: only the driver's own fields are checked for leak words; the agent's words are its own (AGENT_FIELDS).
    if leaks(json.dumps(own(doc), ensure_ascii=False)):
        raise ValueError(f"{answer_path.name}: the answer file holds a leak word outside the agent's own words")
    # The acceptance run of 8 December 2026: a fixture judged on its screen refused every answer file, so the findings
    # and friction of its played attempts never reached the report (lv4-protect, lv7-macro and lv8-star). Its answer
    # file now carries them; any answer it gives is recorded and never completes the attempt, as the screen alone does.
    screen = (fixture.get("answer") or {}).get("kind") != "value"
    key = unit_key(profile, fixture_id, seed, seed is not None)
    attempt = doc["attempt"]
    played = [(folder, record) for folder, record in nearby(out, RECORD, ledgers)
              if record.get("format") == RECORD_FORMAT and record.get("key") == key
              and record.get("attempt") == attempt]
    if not played:
        raise ValueError(f"{unit} has no attempt {attempt} under its key to answer")
    # Fable's gate-6 minor: once the next attempt has a record, the agent has seen more than this attempt showed.
    if any(r.get("format") == RECORD_FORMAT and r.get("key") == key and r.get("attempt") == attempt + 1
           and r.get("status") != "not_run" for _, r in nearby(out, RECORD, ledgers)):
        raise ValueError(f"{unit}'s attempt {attempt + 1} has a record: attempt {attempt} takes no answer any more")
    # R-m2: a not_run or started record of the same key and attempt (a copy, or a launch that stopped) may be found
    # first; the record that played is the one answered, and only when none played is the answer refused.
    folder, record = next(((f, r) for f, r in played if r.get("status") in ("played", "failed")
                           and (f / UNIT / "dumps.jsonl").is_file()), played[0])
    dumps_file = folder / UNIT / "dumps.jsonl"
    if record.get("status") not in ("played", "failed") or not dumps_file.is_file():
        raise ValueError(f"{unit}'s attempt {attempt} was not played, or its dumps were not kept")
    script = folder / UNIT / "script.json"
    if script.is_file() and load_json(script).get("answer") is not None:
        raise ValueError(f"{unit}'s attempt {attempt} answered in its script: one answer per attempt")
    if any(other.get("key") == key and other.get("attempt") == attempt
           for _, other in nearby(out, ANSWERED, ledgers) if other.get("format") == ANSWERED_FORMAT):
        raise ValueError(f"{unit}'s attempt {attempt} has an answer already: one answer per attempt")
    dumps = [json.loads(line) for line in dumps_file.read_text(encoding="utf-8").splitlines() if line.strip()]
    answered = {"format": ANSWERED_FORMAT, "unit": unit, "key": key, "attempt": attempt,
                "script_sha256": record.get("script_sha256"), "answer_sha256": hashlib.sha256(raw).hexdigest(),
                "answer": doc["answer"],
                "completed": None if screen else completed(fixture, {"answer": doc["answer"]}, dumps),
                "findings": findings, "friction": friction(doc, unit)}
    if leaks(json.dumps(own(answered), ensure_ascii=False)):
        raise RuntimeError("the answer's record would hold a leak word outside the agent's own words")
    out.mkdir(parents=True)
    write_json(out / ANSWERED, answered)
    return 0, answered


def run_check(unit: str, name: str, script_path: Path, out: Path, lane: str, build: Path | None,
              player) -> tuple[int, dict]:
    """A check unit with no agent: a D02 script played as d02_run plays it, judged by d02_run's own expectations."""
    if name not in d02_run.EXPECT:
        raise ValueError(f"no D02 script named {name} in d02_run's table")
    doc = load_json(script_path)
    if doc.get("format") != "magic600-d02-script/1" or doc.get("name") != name:
        raise ValueError(f"{script_path.name} is not the D02 script {name}")
    out.mkdir(parents=True)
    record = {"format": RECORD_FORMAT, "unit": unit, "key": unit_key(CHECK, name, None, False), "profile": CHECK,
              "fixture": name, "lane": lane, "sealed": False, "status": None, "problems": []}
    # The script's own expectations judge it: play() keeps d02_run's entry for a D02 script's name.
    dumps, problems = player(name, script_path, out / RUN, build, None, lane, None, name in d02_run.IN_SAMPLE_MODE)
    # B-11: the window the check played in, from the start's dump. In the chrome lane it must have the size the script
    # names, as a unit's must have its record's; the window lane's is recorded and not judged.
    resolution = doc.get("resolution") if isinstance(doc.get("resolution"), str) else None
    record.update(resolution=resolution, window=played_window(dumps))
    wrong = size_problem(record["window"], resolution) if lane == "chrome" and resolution else None
    if wrong:
        problems = [*problems, wrong]
    record.update(status="played" if not problems else "failed", problems=problems)
    write_json(out / RECORD, record)
    return (0 if not problems else 1), record


def records(run: Path) -> list[tuple[Path, dict]]:
    found = []
    for path in sorted(run.rglob(RECORD)):
        try:
            doc = load_json(path)
        except (OSError, ValueError):
            continue
        if doc.get("format") == RECORD_FORMAT:
            found.append((path.parent, doc))
    return found


def unreadable(run: Path) -> list[str]:
    """B-9: the records and answers under the run's folder that cannot be read, as their folders' places in it. The
    report skips them, so it says which they are: each may be an attempt that the totals do not count."""
    found = []
    for name in (RECORD, ANSWERED):
        for path in sorted(run.rglob(name)):
            try:
                load_json(path)
            except (OSError, ValueError):
                found.append(path.parent.relative_to(run).as_posix())
    return sorted(set(found))


def machine_findings(run: Path) -> list[dict]:
    """The run machine's own findings (CS Q9): a warm-up whose only mismatch was the foreground rule is the cold start's
    hold of the foreground. It is never a planted defect, a false alarm or an agent's finding."""
    path = run / WARM_UP
    try:
        warm = load_json(path) if path.is_file() else None
    except (OSError, ValueError):
        warm = None
    if not isinstance(warm, dict) or warm.get("kind") != "foreground":
        return []
    return [{"finding": "a cold start after logon held the foreground for more than five seconds (the warm-up's only "
                        "mismatch)",
             "warm_up": {key: warm.get(key) for key in ("exit", "seconds", "kind")},
             "note": "a machine finding for the design table, functional evidence only: never a planted defect, a "
                     "false alarm or an agent's finding"}]


def started(run: Path) -> dict | None:
    """The run's STARTED facts (run_id, sha, suite, start), which run.ps1 pushes before it polls (E-F7)."""
    path = run / "STARTED"
    try:
        doc = load_json(path) if path.is_file() else None
    except (OSError, ValueError):
        return None
    return {key: doc.get(key) for key in ("run_id", "sha", "suite", "start")} if isinstance(doc, dict) else None


def report(run: Path, defects_path: Path | None = None, judged_path: Path | None = None) -> dict:
    """The run's report: per profile, the units and their scores; the defects found against the sealed list, with
    false alarms (from a judge's file, when given); the boundary ledger; the friction list; and the attempt audit.
    Only the report names defects."""
    units = records(run)
    # E-F1: an answer after play gives its attempt's completion (one per attempt; the first found counts), and (F-1)
    # its findings and friction.
    answers: dict[tuple, dict] = {}
    for path in sorted(run.rglob(ANSWERED)):
        try:
            doc = load_json(path)
        except (OSError, ValueError):
            continue
        if isinstance(doc, dict) and doc.get("format") == ANSWERED_FORMAT:
            answers.setdefault((doc.get("key"), doc.get("attempt")), doc)
    defects = load_defects(defects_path) if defects_path else None
    judged = load_json(judged_path) if judged_path else None
    if judged is not None and judged.get("format") != JUDGED_FORMAT:
        raise ValueError(f"the judged file is not {JUDGED_FORMAT}")
    # A judged file covers every played attempt (unit#attempt); a missing one is refused, not left unjudged.
    if judged is not None:
        needed = {f"{r['unit']}#{r.get('attempt')}" for _, r in units
                  if r["profile"] != CHECK and r["status"] in ("played", "failed")}
        missing = sorted(needed - set((judged.get("units") or {})))
        if missing:
            raise ValueError(f"the judged file has no verdict for {', '.join(missing)}")
    profiles: dict[str, dict] = {}
    keys: dict[str, set] = {}
    per_unit: dict[str, dict] = {}
    verdicts = 0
    boundary_total, frictions, planted, found, false_alarms, unjudged = 0, [], [], [], 0, []
    for folder, record in units:
        keys.setdefault(record["key"], set()).add((record.get("attempt"), record.get("script_sha256")))
        if record["profile"] == CHECK:
            profiles.setdefault(CHECK, {"units": 0, "passed": 0})
            profiles[CHECK]["units"] += 1
            profiles[CHECK]["passed"] += record["status"] == "played"
            continue
        p = profiles.setdefault(record["profile"], {"units": 0, "completed": 0, "not_built": 0, "not_run": 0, "failed": 0,
                                                    "operations": [], "recoveries": 0, "words": 0, "keys": set()})
        # A unit not built or not run never played: it is counted apart, not among the profile's units.
        if record["status"] in ("not_built", "not_run"):
            p[record["status"]] += 1
            continue
        p["units"] += 1
        p["failed"] += record["status"] != "played"
        answered = answers.get((record["key"], record.get("attempt"))) or {}
        # Only a play that did not fail completes, by its own record or by its answer after play (A-14, B-12).
        done = record["status"] == "played" and (record.get("completed") is True or answered.get("completed") is True)
        p["completed"] += done
        # Completion per unit, with the first attempt that completed (the minors of Fable's gate-6 check).
        row = per_unit.setdefault(record["unit"], {"attempts": 0, "completed_attempt": None, "planted": False})
        row["attempts"] += 1
        if done and (row["completed_attempt"] is None or record.get("attempt", 0) < row["completed_attempt"]):
            row["completed_attempt"] = record.get("attempt")
        if done:
            p["operations"].append(record.get("operations", 0))
        p["recoveries"] += record.get("recoveries", 0)
        p["words"] += record.get("words", 0)
        p["keys"] |= set(record.get("keys", []))
        boundary_total += (record.get("boundary") or {}).get("total", 0)
        frictions += record.get("friction", []) + list(answered.get("friction") or [])
        verdict = (judged or {}).get("units", {}).get(f"{record['unit']}#{record.get('attempt')}")
        if verdict is not None:
            verdicts += 1
            # A false alarm counts on every judged attempt, clean or planted.
            false_alarms += int(verdict.get("false_alarms", 0))
        if defects is not None and record.get("sealed"):
            defect = select(defects, record["profile"], record["fixture"], record["seed"])
            if defect["change"]:
                # F-2: an attempt saw its defect only when its dumps reached the agent.
                planted.append({"unit": record["unit"], "attempt": record.get("attempt"), "defect": defect["id"],
                                "seen": record.get("dumps", 0) > 0})
                row["planted"] = True
            if verdict is None:
                script = folder / UNIT / "script.json"
                said = answered.get("findings") if "findings" in answered else \
                    load_json(script).get("findings", []) if script.is_file() else []
                unjudged.append({"unit": record["unit"], "attempt": record.get("attempt"), "defect": defect["id"],
                                 "findings": said})
            else:
                found += [d for d in verdict.get("found", []) if d == defect["id"]]
    for p in profiles.values():
        if "keys" in p:
            ops = p.pop("operations")
            p["operations_per_task"] = round(sum(ops) / len(ops), 1) if ops else None
            p["keys"] = len(p["keys"])
    # F-2: the defects at least one attempt saw; the others are listed as unseen. The outside review's A-13: the
    # gate's rate (ADR-D03.56) is over every planted defect, so a defect that no attempt saw is not found; the rate
    # over the defects an attempt saw is given beside it.
    planted_ids = sorted({row["defect"] for row in planted if row["seen"]})
    unseen_ids = sorted({row["defect"] for row in planted} - set(planted_ids))
    split = {kind: {"units": sum(1 for r in per_unit.values() if r["planted"] == (kind == "planted")),
                    "completed": sum(1 for r in per_unit.values()
                                     if r["planted"] == (kind == "planted") and r["completed_attempt"] is not None)}
             for kind in ("clean", "planted")}
    doc = {"format": REPORT_FORMAT, "units": len(units), "profiles": profiles,
           "boundary": {"total": boundary_total, "gate": 0, "passed": boundary_total == 0},
           "friction": frictions,
           "attempts_over_cap": sorted(key for key, seen in keys.items() if len(seen) > CAPS["attempts"]),
           # E9: Track B's estimate on sample data, or the budget per star when no unit completed a star cycle.
           "estimate": estimate(units),
           # A profile with no built fixture among its own or its passed levels has no unit that can play (CS M1).
           "short": [profile for profile in PROFILES if not playable(profile)],
           "transferred": NOT_MEASURED,
           "answers": len(answers),
           # E-F9: the totals count attempts (played or failed after starting) apart from units not run, units not
           # built and answers, none of which is an attempt's play.
           "totals": {"attempts": sum(1 for _, r in units if r["profile"] != CHECK and r["status"] not in ("not_built",
                                                                                                         "not_run")),
                      "not_run": sum(1 for _, r in units if r["status"] == "not_run"),
                      "not_built": sum(1 for _, r in units if r["status"] == "not_built"),
                      "answers": len(answers)},
           # E-F9: the run this report is on, as run.ps1 announced it (E-F7), or None outside a run's folder.
           "started": started(run),
           "machine_findings": machine_findings(run),
           # B-9: the records and answers that could not be read; none of them is in the counts above.
           "unreadable": unreadable(run),
           "per_unit": per_unit,
           "split": split}
    if defects is not None:
        caught = sorted(set(found) & set(planted_ids))
        doc["defects"] = {"planted": planted_ids, "unseen": unseen_ids, "found": caught, "false_alarms": false_alarms,
                          # null, not 0.0, when no verdict was given
                          "catch_rate": round(len(caught) / len(planted_ids + unseen_ids), 3)
                          if planted_ids + unseen_ids and verdicts else None,
                          "catch_rate_seen": round(len(caught) / len(planted_ids), 3) if planted_ids and verdicts else None,
                          "unjudged": unjudged, "units": planted,
                          "not_plantable": ["a late result overwriting a newer one",
                                            "a key whose meaning changes with the hovered view without the key map "
                                            "saying so", "a control that cannot take keyboard focus",
                                            "the commit key accepted while a preview settles"]}
    return doc


def main(argv: list[str] | None = None) -> int:
    # Every line the driver prints goes to unit.log, which the runner pushes: none may hold a leak word, so the usage
    # and argparse's errors (which name the options) are replaced by one fixed line (Fable's closure check).
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0], usage=argparse.SUPPRESS)

    def refuse(message: str):
        print("solve_test: the command line is not one that the runner gives")
        raise SystemExit(2)
    parser.error = refuse
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--unit", help="PROFILE/FIXTURE")
    action.add_argument("--brief", metavar="PROFILE/FIXTURE", help="write the unit's brief into --out")
    action.add_argument("--report", type=Path, metavar="RUN_FOLDER")
    action.add_argument("--answer", metavar="PROFILE/FIXTURE", help="answer a played attempt (--script: its file)")
    parser.add_argument("--script", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--lane", choices=LANES)
    parser.add_argument("--defects", type=Path)
    parser.add_argument("--seed", type=int)
    parser.add_argument("--judged", type=Path)
    parser.add_argument("--build", type=Path)
    parser.add_argument("--ledger", type=Path, action="append",
                        help="a folder of earlier attempts' records (the run's pushed results); repeatable")
    args = parser.parse_args(argv)
    try:
        if args.report:
            doc = report(args.report, args.defects, args.judged)
            write_json(args.report / (JUDGED_REPORT if args.judged else "report.json"), doc)
            print(f"M600_D03_REPORT units={doc['units']} boundary={doc['boundary']['total']}")
            return 0
        if args.brief:
            profile, fixture = parse_unit(args.brief)
            if args.out is None or args.out.exists():
                raise ValueError("--out must be a new folder")
            args.out.mkdir(parents=True)
            write_json(args.out / "brief.json", brief(profile, unit_fixture(profile, fixture)))
            return 0
        if args.answer:
            if args.script is None or args.out is None or args.defects is not None:
                raise ValueError("--answer needs --script and --out, and reads no list")
            code, answered = answer_unit(args.answer, args.script, args.out.resolve(), args.seed, args.ledger)
            print(f"M600_D03_ANSWER unit={answered['unit']} attempt={answered['attempt']} "
                  f"completed={answered['completed']}")
            return code
        if args.script is None or args.out is None or args.lane is None:
            raise ValueError("--unit needs --script, --out and --lane")
        if args.seed is not None and not 0 <= args.seed <= 2147483647:
            raise ValueError("--seed is 0 to 2147483647")
        code, record = run_unit(args.unit, args.script, args.out.resolve(), args.lane, args.build, args.defects,
                                args.seed, ledgers=args.ledger)
    except (ValueError, OSError) as error:
        print(f"solve_test: {error}")
        return 2
    except Exception as error:  # a crash prints no traceback, whose source lines would name the list
        print(f"solve_test: the unit stopped: {type(error).__name__}")
        return 1
    if record["status"] == "not_built":
        print(f"M600_D03_UNIT_NOT_BUILT unit={record['unit']} blocked={record.get('blocked')}")
        return NOT_BUILT_EXIT
    if record["status"] == "not_run":
        print(f"M600_D03_UNIT_NOT_RUN unit={record['unit']} state={record['fixture']}")
        return NOT_RUN_EXIT
    if "window" in record:  # the unit played: its log states the window, so a run says what its lane's window was
        print(f"M600_D03_UNIT_WINDOW unit={record['unit']} lane={record['lane']} {window_line(record['window'])} "
              f"record={record['resolution']}")
    print(f"M600_D03_UNIT_{'PASS' if code == 0 else 'FAIL'} unit={record['unit']} status={record['status']} "
          f"completed={record.get('completed')} boundary={(record.get('boundary') or {}).get('total')}")
    return code


if __name__ == "__main__":
    sys.exit(main())
