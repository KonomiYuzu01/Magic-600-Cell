"""ADR-D03's device sitting on the owner's machine, in order, with one command.

    python -B tools/perf/d03/sitting.py [--only scripted|hand|hand-input|hand-look|gate|d02-r5] [--resume STAMP]
                                        [--build DIR] [--dry-run] [--rehearse] [--skip-build-check]
                                        [--quiet-limit S] [--seed N]

The rows are tools/perf/d03/rows.json (make_rows.py writes it from docs/progress/1.0/adr-d03-build-framework.md:
section 2's "GS. The gate sitting", rows 1 to 11, and section 12.6's "The owner's sitting", rows 12 on). Each row is
cut into parts, and each part is scripted, hand, gate or missing. The phases, in this order:

(a) The build. The product build (renderer/shell/build_product.py, work/build/c9-product/<stamp>/) must be HEAD's:
    product.json names HEAD and a clean tree, and build_product.verify() recomputes every part. The newest such build
    is taken (or --build); with none, build_product.py builds one. A checkout with changes under renderer, rust or
    assets is refused: its build would not be HEAD's. The D02 session fixtures of the states the scripted rows need
    (build_d02_fixtures.py, which keeps a fixture that matches) are written last.
(b) The scripted parts, unattended: each script once, through renderer/shell/d02_run.py with the build, into its own
    new run folder. Its exit code (0 pass, 1 fail, 2 refused), its PASS or FAIL line and its folder are recorded.
    Leave the machine alone: a click into a window fails that script's run (the owner's window rule).
(c) The hand parts that need input, guided (rows.json "needs"; owner, 9 December 2026: the look parts move to K2's
    wiring round 1, checked there from the capture workflow's screenshots with a Gemini pre-check, so the sitting
    never asks them; --only hand-look walks them on request, and the summary lists the unanswered ones as "moved",
    never as not run or missing). The parts are grouped by the product window they need (rows.json "windows"), so each
    window opens once: launch.py with --frame and the window's flags, a new run folder each time, and the shell's
    fresh copy of its session fixture. A --d02 window never takes the focus: click into it to act, and back into this
    console to answer. For each part the row's number and text are printed, and one line is read:
      p [note]   pass                 f [note]   fail
      n note     a note (an answer to the row's "say whether" questions, or a finding)
      s          skip for now (asked again on --resume)
      o          open this window again (after it closed)
      w          watch the part's script play (rows that name one)
      q          stop here; --resume STAMP goes on later
    Every answer is saved at once to work/d03-sitting/<stamp>/answers.json. A part a row needs in two windows is
    asked in each. Row 2 draws ten commands at random from the palette's command list and prints them.
Before the owner's start of (d) or (e), while the owner is still at the machine, when a PresentMon run is left to
    do: the owner's two declarations (below), then the integrator's dry run of docs/progress/1.0/adr-d02-gate-results.md
    "Before the sitting" step 4 (presentmon_run.py run --row G5S --short-trace --runs 1 --state wj-ia-300, about two
    minutes, never evidence). It must score its one run valid and the row insufficient; if it does not, the sitting
    says so at once and the PresentMon runs of (d) and (e) are recorded as not run with its log, while the rest goes
    on. Nothing after the owner's start waits for the owner.
(d) The gate parts, last: after the owner's start and the quiet-machine wait (work/experiments/c9-present-probe/
    run_probe.py --check-only, every 15 s, up to --quiet-limit seconds; a wait that runs out is logged and the run
    goes on, as tools/perf/c9/unattended.ps1 does), each gate part whose rows.json entry names a gate_d02.py row runs
    renderer/shell/gate_d02.py --row ID --foreground once (the method of gate_d02.py and tools/perf/d02/gate_row.py),
    then, when it names a presentmon_row, three cold runs on the PresentMon route scored together, as (e) runs a
    scene. The part passes only when both pass. A gate part that names no gate_d02.py row is recorded as missing:
    nothing stands in for it.
(e) ADR-D02's open PresentMon reruns (rows.json "d02_r5": R5 rows 1 to 3 of
    docs/architecture/1.0/renderer/ADR-R01-R5-jumble-rows.md, by its section 4), after the gate parts, so that the
    owner sits once. The owner declares once whether the GPU's overclock and frame generation are off (recorded as
    said; a run declared otherwise is invalid). tools/perf/d02/presentmon_run.py check runs first. Then each scene of
    kind gate runs three cold runs, each after the quiet-machine wait: presentmon_run.py run --runs 1 (PresentMon
    frame times over a 192 s trace, the gate's conditions and a clock log with each run, the build identity in every
    record), and presentmon_gate.py scores the three runs together into pm-row.json (0 met, 3 not met or insufficient,
    4 invalid). A scene of kind missing is recorded as missing; R5's rows left out are printed with their reasons. A
    GPU driver event (presentmon_run.py's exit 6) stops the D02 part.

Then summary.json and summary.md in the same folder: every row with its kind and result (pass, fail, note, skip,
missing, not run, moved), the counts by kind and result, the look parts under "moved to K2 wiring round 1 (owner,
9 December 2026)", the D02 scenes, the head and the build identity. sitting.log has
one line per step. A failing step is recorded and the sitting goes on; a failing row is never tuned away.

--only runs (a) and that phase (hand or hand-input: the input parts; hand-look: the look parts; gate: D03's gate
parts; d02-r5: the D02 scenes). --rehearse runs only (a) and (b),
for a free GitHub Windows runner: the runner has no
GPU, so its scripted results are a rehearsal of the flow, never evidence. --dry-run prints every command and the
walkthrough's windows and rows, and creates and launches nothing. --skip-build-check skips (a) (for a dry run off
Windows; the summary says so). --resume STAMP goes on with that sitting's folder and build, and skips what it holds.

Windows and the engine environment (tools/.venv/engine); tools/perf/d03/sitting.ps1 starts it. Scripted rows prove
nothing about Windows input (GS); headless runs of this file prove nothing about the product. Exit 0 when the phases
ran, 2 when refused, 3 when stopped early (q, Ctrl+C or the end of input).
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import datetime as dt
import json
import os
import random
import secrets
import subprocess
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ROWS_FILE = HERE / "rows.json"
SITTINGS = Path("work") / "d03-sitting"
PRODUCTS = Path("work") / "build" / "c9-product"
SCRIPTS = Path("renderer") / "shell" / "d02_scripts"
D02_RUN = "renderer/shell/d02_run.py"
LAUNCH = "renderer/shell/launch.py"
BUILD_PRODUCT = "renderer/shell/build_product.py"
FIXTURES = "renderer/shell/build_d02_fixtures.py"
GATE = "renderer/shell/gate_d02.py"
PROBE = "work/experiments/c9-present-probe/run_probe.py"
PM_RUN = "tools/perf/d02/presentmon_run.py"
PM_GATE = "tools/perf/d02/presentmon_gate.py"
# The default run's phases after the build; "hand" walks the input parts only (owner, 9 December 2026).
PHASES = ("scripted", "hand", "gate", "d02-r5")
# What --only takes: "hand-input" is "hand"; "hand-look" walks the look parts, never part of the default run.
ONLY = ("scripted", "hand", "hand-input", "hand-look", "gate", "d02-r5")
HAND_NEEDS = {"hand": "input", "hand-input": "input", "hand-look": "look"}
# The palette's command list: the command table and the rows the product registers beside it (CommandPalette).
PALETTE = ("docs/progress/1.0/command-table.json", "tools/looklab/data/design/command-rows-d02.json",
           "tools/looklab/data/design/command-rows-d03.json", "tools/looklab/data/design/command-rows-draft.json")
HIGH_CONTRAST = "appearance.high_contrast.set"
ANSWERS = "answers.json"
ANSWERS_FORMAT = "magic600-d03-sitting-answers/1"
SUMMARY_FORMAT = "magic600-d03-sitting-summary/1"
PASS, FAIL, NOTE, SKIP, MISSING, NOT_RUN = "pass", "fail", "note", "skip", "missing", "not run"
# A look part the sitting does not walk and nobody answered (owner, 9 December 2026: rows.json "needs").
MOVED = "moved"
MOVED_HEADING = "moved to K2 wiring round 1 (owner, 9 December 2026)"
# A part's or a row's result from several: the first of these that occurs.
PRECEDENCE = (FAIL, MISSING, NOT_RUN, SKIP, NOTE, MOVED, PASS)
ANSWERED = (PASS, FAIL, NOTE)
VERDICTS = {"p": PASS, "pass": PASS, "f": FAIL, "fail": FAIL, "n": NOTE, "note": NOTE, "s": SKIP, "skip": SKIP}
ACTIONS = {"o": "open", "open": "open", "w": "watch", "watch": "watch", "q": "quit", "quit": "quit"}
SCRIPT_EXITS = {0: PASS, 1: FAIL, 2: FAIL}
GATE_EXITS = {0: (PASS, None), 1: (FAIL, None), 2: (FAIL, "refused (exit 2)"), 3: (FAIL, "invalid run (exit 3)")}
# presentmon_gate.py's exit codes (tools/perf/c9/evidence.py's).
PM_EXITS = {0: (PASS, None), 1: (FAIL, "record not written (exit 1)"), 2: (FAIL, "refused (exit 2)"),
            3: (FAIL, "not met or insufficient (exit 3)"), 4: (FAIL, "invalid (exit 4)"), 5: (FAIL, "synthetic (exit 5)")}
PM_GPU_EVENT = 6
D02_RUNS = 3
PM_RUN_CAP_S = 2700
# The integrator's dry run before the PresentMon runs (docs/progress/1.0/adr-d02-gate-results.md "Before the
# sitting" step 4): a 30 s trace of this row at this quick state, about two minutes and never evidence, whose one run
# must be valid and whose row must score insufficient.
PM_DRY_ROW, PM_DRY_STATE, PM_DRY_CAP_S = "G5S", "wj-ia-300", 900
SCRIPT_CAP_S = 900
BUILD_CAP_S = 7200
FIXTURE_CAP_S = 3600
GATE_CAP_S = 3600
QUIET_LIMIT_S = 1800
QUIET_STEP_S = 15
KEYBOARD_MINUTES = 5
DRAW = 10
HELP = ("p [note] pass, f [note] fail, n note, s skip for now, o open the window again, w watch the script play, "
        "q stop (resume later)")


class Refused(Exception):
    """The sitting must not start or go on."""


class Stopped(Exception):
    """The owner stopped the sitting; it resumes with --resume."""


def utc(now=None) -> str:
    return (now or dt.datetime.now(dt.timezone.utc)).strftime("%Y-%m-%dT%H:%M:%SZ")


def combine(results) -> str:
    results = list(results)
    return next((result for result in PRECEDENCE if result in results), NOT_RUN)


def load_rows(path: Path = ROWS_FILE) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def palette(root: Path = ROOT) -> list[dict]:
    """The palette's command list, each id once, in the registry's order."""
    seen, rows = set(), []
    for name in PALETTE:
        data = json.loads((root / name).read_text(encoding="utf-8"))
        for section in data.values():
            if not isinstance(section, list):
                continue
            for row in section:
                if isinstance(row, dict) and "id" in row and "label" in row and row["id"] not in seen:
                    seen.add(row["id"])
                    rows.append({"id": row["id"], "label": row["label"]})
    return rows


def draw(commands: list[dict], seed: int, count: int = DRAW) -> list[dict]:
    """Row 2's commands: `count` of the palette's rows at random (high contrast is asked apart)."""
    pool = [row for row in commands if row["id"] != HIGH_CONTRAST]
    return random.Random(seed).sample(pool, count)


def parse_answer(text: str) -> tuple[str | None, str]:
    """(a verdict or an action, the note) from one console line; (None, '') when it is neither."""
    words = text.strip().split(maxsplit=1)
    if not words:
        return None, ""
    first = words[0].lower()
    note = words[1].strip() if len(words) > 1 else ""
    if first in VERDICTS:
        return VERDICTS[first], note
    if first in ACTIONS:
        return ACTIONS[first], note
    return None, ""


def scripted_items(rows: dict) -> list[dict]:
    """Every script the scripted parts name, once, in row order, with the parts it serves."""
    items: dict[str, dict] = {}
    for row in rows["rows"]:
        for part in row["parts"]:
            if part["kind"] != "scripted":
                continue
            for script in part["scripts"]:
                key = script["name"] + (f"@{script['state']}" if script.get("state") else "")
                item = items.setdefault(key, {"key": key, "name": script["name"], "state": script.get("state"),
                                              "serves": []})
                item["serves"].append(f"{row['row']}.{part['id']}")
    return list(items.values())


def hand_items(rows: dict, needs: str | None = None) -> list[dict]:
    """Every hand part (with `needs`, those that need it: input or look) in every window it needs; a part with no
    window is asked once, after the windows."""
    items = []
    for row in rows["rows"]:
        for part in row["parts"]:
            if part["kind"] != "hand" or (needs is not None and part.get("needs", "input") != needs):
                continue
            for window in part.get("windows") or [None]:
                key = f"{row['row']}.{part['id']}" + (f"@{window}" if window else "")
                items.append({"key": key, "row": row["row"], "part": part, "window": window,
                              "others": [w for w in part.get("windows") or [] if w != window],
                              "parts": len(row["parts"])})
    return items


def walk_order(rows: dict, items: list[dict]) -> list[tuple[str | None, list[dict]]]:
    """The windows in rows.json's order, each with its parts (those shown before it opens first), then no window."""
    order = []
    for window in list(rows["windows"]) + [None]:
        group = [item for item in items if item["window"] == window]
        if group:
            group.sort(key=lambda item: (not item["part"].get("before_open", False), item["row"], item["part"]["id"]))
            order.append((window, group))
    return order


def gate_items(rows: dict) -> list[dict]:
    return [{"key": f"{row['row']}.{part['id']}", "row": row["row"], "part": part}
            for row in rows["rows"] for part in row["parts"] if part["kind"] == "gate"]


def window_command(python: str, window: dict, out: Path, build: Path) -> list[str]:
    command = [python, "-B", LAUNCH, "--out", str(out), "--build", str(build), "--frame", *window["flags"]]
    if window.get("puzzle") and window["puzzle"] != "jumble-off":
        command += ["--puzzle", window["puzzle"]]
    if window.get("resolution"):
        command += ["--resolution", window["resolution"]]
    return command


class Sitting:
    def __init__(self, args, root: Path = ROOT, rows: dict | None = None, ask=input, say=print,
                 popen=subprocess.Popen, run=subprocess.run, sleep=time.sleep, now=None,
                 python: str = sys.executable):
        self.args = args
        self.root = root
        self.rows = rows if rows is not None else load_rows()
        self.ask, self.say, self.popen, self.run, self.sleep = ask, say, popen, run, sleep
        self.now = now or (lambda: dt.datetime.now(dt.timezone.utc))
        self.python = python
        self.dry = bool(args.dry_run)
        self.mode = "dry run" if self.dry else "rehearsal" if args.rehearse else "sitting"
        self.build: Path | None = None
        self.product: dict = {}
        self.window: dict | None = None  # {"name", "process", "out"}
        self.stamp = args.resume or (self.now().strftime("%Y%m%dT%H%M%SZ") + ("-rehearse" if args.rehearse else ""))
        self.folder = root / SITTINGS / self.stamp
        self.answers: dict = {}
        self.gates_started = False

    # ---- records ---------------------------------------------------------------------------------------------------
    def rel(self, path) -> str:
        """A path as the records write it: relative to the checkout, or a placeholder outside it (no private path)."""
        try:
            return Path(path).resolve().relative_to(self.root.resolve()).as_posix()
        except ValueError:
            return "<outside the checkout>"

    def shown(self, command: list[str]) -> str:
        """A command as the console and the log show it: python for the interpreter, checkout paths relative."""
        parts = ["python"]
        for argument in command[1:]:
            parts.append(self.rel(argument) if os.path.isabs(argument) else argument)
        return " ".join(f'"{part}"' if " " in part else part for part in parts)

    def log(self, step: str, code, run=None, note: str | None = None) -> None:
        line = f"{utc(self.now())} {step} exit={'none' if code is None or code == '' else code} run={run or '-'}"
        if note:
            line += f" | {note}"
        self.say(line)
        if not self.dry:
            with open(self.folder / "sitting.log", "a", encoding="utf-8", newline="\n") as handle:
                handle.write(line + "\n")

    def save(self) -> None:
        if self.dry:
            return
        self.answers["saved"] = utc(self.now())
        temporary = self.folder / (ANSWERS + ".tmp")
        temporary.write_text(json.dumps(self.answers, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
        os.replace(temporary, self.folder / ANSWERS)

    def start(self) -> None:
        if self.args.resume:
            path = self.folder / ANSWERS
            if not path.is_file():
                raise Refused(f"no sitting {self.args.resume} under {SITTINGS.as_posix()}")
            self.answers = json.loads(path.read_text(encoding="utf-8"))
            if self.answers.get("format") != ANSWERS_FORMAT:
                raise Refused(f"{SITTINGS.as_posix()}/{self.args.resume}/{ANSWERS} is not {ANSWERS_FORMAT}")
        else:
            if not self.dry:
                if self.folder.exists():
                    raise Refused(f"{self.rel(self.folder)} exists; a sitting folder is never reused")
                self.folder.mkdir(parents=True)
            self.answers = {"format": ANSWERS_FORMAT, "stamp": self.stamp, "mode": self.mode, "started": utc(self.now()),
                            "rows": self.rel(ROWS_FILE), "build": None, "build_check": None, "scripts": {},
                            "hand": {}, "gates": {}, "d02_r5": {}, "windows": {}, "watched": {}}
        self.answers.setdefault("d02_r5", {})
        self.save()
        self.log("start", 0, self.rel(self.folder) if not self.dry else f"{SITTINGS.as_posix()}/{self.stamp}",
                 f"mode {self.mode}; phases {', '.join(self.phases())}")

    def phases(self) -> list[str]:
        if self.args.rehearse:
            return ["build", "scripted"]
        if self.args.only:
            return ["build", self.args.only]
        return ["build", *PHASES]

    # ---- children --------------------------------------------------------------------------------------------------
    def run_logged(self, command: list[str], log: Path, cap: float) -> tuple[object, float, list[str]]:
        """Runs a child to its end (or `cap` seconds, then its tree is stopped); its output goes to `log`."""
        log.parent.mkdir(parents=True, exist_ok=True)
        start = time.monotonic()
        with open(log, "w", encoding="utf-8", errors="replace") as handle:
            process = self.popen(command, cwd=str(self.root), stdout=handle, stderr=subprocess.STDOUT)
            try:
                code = process.wait(timeout=cap)
            except subprocess.TimeoutExpired:
                stop_tree(process)
                code = "timeout"
        text = log.read_text(encoding="utf-8", errors="replace").splitlines() if log.is_file() else []
        return code, round(time.monotonic() - start, 1), text

    # ---- (a) the build ---------------------------------------------------------------------------------------------
    def git(self, *arguments: str) -> str:
        return subprocess.run(["git", "-C", str(self.root), *arguments], capture_output=True, text=True,
                              check=True).stdout.strip()

    def builds(self) -> list[Path]:
        """Product builds, newest first."""
        return sorted((path.parent for path in (self.root / PRODUCTS).glob("*/product.json")),
                      key=lambda path: path.name, reverse=True)

    @staticmethod
    def record_of(build: Path) -> dict:
        try:
            return json.loads((build / "product.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}

    def verify(self, build: Path) -> dict:
        sys.path.insert(0, str(ROOT / "renderer" / "shell"))
        import build_product  # noqa: E402  (renderer/shell; imported only here)
        try:
            return build_product.verify(build)
        except build_product.ProductError as error:
            raise Refused(f"the product build {self.rel(build)} does not verify: {error}") from None

    def check_build(self) -> None:
        recorded = self.answers.get("build")
        if self.args.skip_build_check:
            build = Path(self.args.build).resolve() if self.args.build else None
            if build is None and recorded:
                build = self.root / recorded["folder"]
            if build is None:
                found = self.builds()
                build = found[0] if found else None
            self.build = build if build is not None else self.root / PRODUCTS / "<newest>"
            self.product = self.record_of(self.build) if build is not None else {}
            self.answers["build_check"] = "skipped"
            self.answers["build"] = self.build_record()
            self.save()
            self.log("build", "skipped", self.rel(self.build), "build check skipped: not a sitting's evidence")
            return
        head = self.git("rev-parse", "HEAD")
        dirty = self.git("status", "--porcelain", "--", "renderer", "rust", "assets") != ""
        if dirty and not self.dry:
            raise Refused("the checkout has changes under renderer, rust or assets; a sitting runs on a build of HEAD "
                          "from a clean tree")
        if recorded and recorded.get("head") != head:
            raise Refused(f"sitting {self.stamp} ran on {recorded.get('head', '')[:12]}, and HEAD is {head[:12]}: "
                          "one sitting, one build")
        if recorded:
            build = self.root / recorded["folder"]
        elif self.args.build:
            build = Path(self.args.build).resolve()
        else:
            build = next((path for path in self.builds()
                          if self.record_of(path).get("head") == head and self.record_of(path).get("dirty") is False),
                         None)
        if build is None:
            command = [self.python, "-B", BUILD_PRODUCT]
            if self.dry:
                self.say(f"  [build] no product build of HEAD {head[:12]}: {self.shown(command)}")
                self.build, self.answers["build_check"] = self.root / PRODUCTS / "<new build of HEAD>", "would build"
                self.answers["build"] = self.build_record(head)
                self.fixtures()
                return
            self.say(f"(a) no product build of HEAD {head[:12]}; building one (about half an hour): "
                     f"{self.shown(command)}")
            code, seconds, _ = self.run_logged(command, self.folder / "build.log", BUILD_CAP_S)
            self.log("build/product", code, f"{self.rel(self.folder)}/build.log", f"{seconds} s")
            build = next((path for path in self.builds()
                          if self.record_of(path).get("head") == head and self.record_of(path).get("dirty") is False),
                         None)
            if code != 0 or build is None:
                raise Refused("build_product.py made no build of HEAD; see build.log")
            self.answers["build_check"] = "built"
        product = self.record_of(build) if self.dry else self.verify(build)
        if product.get("head") != head or product.get("dirty") is not False:
            built = "a changed tree" if product.get("dirty") is not False else str(product.get("head", ""))[:12]
            raise Refused(f"the product build {self.rel(build)} was made from {built}, not HEAD {head[:12]}")
        if recorded and recorded.get("identity") != product.get("identity"):
            raise Refused(f"the product build {self.rel(build)} is not the one sitting {self.stamp} ran on")
        self.build, self.product = build, product
        self.answers["build_check"] = self.answers.get("build_check") or "pass"
        self.answers["build"] = self.build_record()
        self.save()
        self.log("build", 0, self.rel(build), f"identity {product.get('identity')}; head {head[:12]}")
        self.fixtures()

    def build_record(self, head: str | None = None) -> dict:
        return {"folder": self.rel(self.build), "identity": self.product.get("identity"),
                "head": self.product.get("head", head), "dirty": self.product.get("dirty")}

    def fixture_states(self) -> list[str]:
        states = []
        phases = self.phases()
        if "scripted" in phases:
            for item in scripted_items(self.rows):
                state = item["state"] or self.script_record(item["name"]).get("state")
                puzzle = self.script_record(item["name"]).get("puzzle", "jumble-on")
                if state and puzzle != "jumble-off" and state not in states:
                    states.append(state)
        if "gate" in phases:
            for item in self.runnable_gates():
                state = item["state"]
                if state and state not in states:
                    states.append(state)
        if "d02-r5" in phases:
            for scene in self.d02_scenes():
                if scene["kind"] == "gate" and scene["state"] not in states:
                    states.append(scene["state"])
        pm = ("gate" in phases and any(item["route_row"] for item in self.runnable_gates())) or \
            ("d02-r5" in phases and any(scene["kind"] == "gate" for scene in self.d02_scenes()))
        if pm and PM_DRY_STATE not in states:
            states.append(PM_DRY_STATE)  # the PresentMon dry run's (pm_dry)
        return states

    def script_record(self, name: str) -> dict:
        try:
            return json.loads((self.root / SCRIPTS / f"{name}.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}

    def fixtures(self) -> None:
        states = self.fixture_states()
        if not states:
            return
        command = [self.python, "-B", FIXTURES] + [part for state in states for part in ("--state", state)]
        if self.dry:
            self.say(f"  [fixtures] {self.shown(command)}")
            return
        code, seconds, _ = self.run_logged(command, self.folder / "fixtures.log", FIXTURE_CAP_S)
        self.log("build/fixtures", code, f"{self.rel(self.folder)}/fixtures.log",
                 f"states {', '.join(states)}; {seconds} s")

    # ---- (b) the scripted parts ------------------------------------------------------------------------------------
    def run_scripted(self) -> None:
        items = scripted_items(self.rows)
        pending = [item for item in items if item["key"] not in self.answers["scripts"]]
        self.say(f"(b) {len(pending)} of {len(items)} scripts to play, about a minute each. Leave the machine alone: "
                 "a click into a window fails that run.")
        for item in pending:
            out = self.folder / "scripted" / item["key"].replace("@", "-at-")
            command = [self.python, "-B", D02_RUN, "--script", item["name"], "--out", str(out),
                       "--build", str(self.build)]
            command += ["--state", item["state"]] if item["state"] else []
            if self.dry:
                self.say(f"  [script {item['key']}, rows {', '.join(item['serves'])}] {self.shown(command)}")
                continue
            out.parent.mkdir(parents=True, exist_ok=True)
            code, seconds, lines = self.run_logged(command, out.parent / f"{out.name}.log", SCRIPT_CAP_S)
            verdict = next((line.strip() for line in reversed(lines) if line.startswith("M600_D02_RUN_")), None)
            last = next((line.strip() for line in reversed(lines) if line.strip()), "")
            self.answers["scripts"][item["key"]] = {
                "script": item["name"], "state": item["state"], "serves": item["serves"], "exit": code,
                "result": SCRIPT_EXITS.get(code, FAIL), "out": self.rel(out), "log": self.rel(out.parent / f"{out.name}.log"),
                "line": verdict or last[:200], "seconds": seconds, "at": utc(self.now())}
            self.save()
            self.log(f"script/{item['key']}", code, self.rel(out), verdict or last[:200])

    # ---- (c) the hand parts ----------------------------------------------------------------------------------------
    def open_window(self, name: str) -> None:
        window = self.rows["windows"][name]
        opened = self.answers["windows"].setdefault(name, [])
        out = self.folder / "hand" / f"{name}-{len(opened) + 1}"
        command = window_command(self.python, window, out, self.build)
        if self.dry:
            self.say(f"  [window {name}] {self.shown(command)}")
            self.window = {"name": name, "process": None, "out": out}
            return
        out.parent.mkdir(parents=True, exist_ok=True)
        log = open(out.parent / f"{out.name}.log", "w", encoding="utf-8", errors="replace")
        process = self.popen(command, cwd=str(self.root), stdout=log, stderr=subprocess.STDOUT)
        log.close()
        opened.append({"out": self.rel(out), "opened": utc(self.now())})
        self.save()
        self.window = {"name": name, "process": process, "out": out}
        self.log(f"window/{name}", "started", self.rel(out), window["says"])
        self.say("The window opens without the focus: click into it to act, and back here to answer.")

    def window_open(self) -> bool:
        process = (self.window or {}).get("process")
        return process is not None and process.poll() is None

    def close_window(self) -> None:
        if not self.window:
            return
        process, name, out = self.window["process"], self.window["name"], self.window["out"]
        self.window = None
        if process is None:
            return
        if process.poll() is None:
            self.say(f"Close the product window ({name}) with its close button to go on.")
        while process.poll() is None:
            self.sleep(0.5)
        opened = self.answers["windows"].get(name) or []
        if opened:
            opened[-1].update(closed=utc(self.now()), exit=process.returncode)
            self.save()
        self.log(f"window/{name}", process.returncode, self.rel(out))

    def show(self, item: dict) -> None:
        part = item["part"]
        row = next(row for row in self.rows["rows"] if row["row"] == item["row"])
        self.say("")
        where = f"part {part['id']} of {item['parts']}" if item["parts"] > 1 else "the row"
        window = f", window {item['window']}" if item["window"] else ", no product window"
        self.say(f"--- Row {item['row']} ({row['source']}; {where}{window}; from: {row['from']})")
        self.say(part["text"])
        if item["others"]:
            self.say(f"  (This part is asked in each of its windows; here, what {item['window']} shows. "
                     f"Also in: {', '.join(item['others'])}.)")
        if part.get("note"):
            self.say(f"  Note: {part['note']}")
        if part.get("draw"):
            self.keyboard_draw()

    def keyboard_draw(self) -> None:
        drawn = self.answers.get("draw")
        if not drawn:
            seed = self.args.seed if self.args.seed is not None else secrets.randbits(32)
            drawn = {"seed": seed, "commands": draw(palette(self.root), seed)}
            self.answers["draw"] = drawn
            self.save()
        self.say(f"  Reach these ten commands with the keyboard only (seed {drawn['seed']}), then switch high "
                 "contrast on:")
        for number, command in enumerate(drawn["commands"], 1):
            self.say(f"   {number:2}. {command['label']}  ({command['id']})")
        if not self.dry:
            until = (dt.datetime.now() + dt.timedelta(minutes=KEYBOARD_MINUTES)).strftime("%H:%M")
            self.say(f"  Five minutes: stop at {until}.")

    def answer(self, item: dict) -> None:
        if self.dry:
            return
        while True:
            try:
                line = self.ask(f"Row {item['row']} > ")
            except EOFError:
                raise Stopped() from None
            verdict, note = parse_answer(line)
            if verdict in (PASS, FAIL, NOTE, SKIP):
                if verdict == NOTE and not note:
                    self.say("A note needs its text: n <text>.")
                    continue
                self.answers["hand"][item["key"]] = {
                    "row": item["row"], "part": item["part"]["id"], "window": item["window"], "result": verdict,
                    "note": note, "at": utc(self.now()),
                    "run": self.rel(self.window["out"]) if self.window and item["window"] else None}
                self.save()
                self.log(f"row/{item['key']}", verdict, None, note or None)
                return
            if verdict == "quit":
                raise Stopped()
            if verdict == "open":
                if not item["window"]:
                    self.say("This part needs no product window.")
                elif self.window_open():
                    self.say("The window is open.")
                else:
                    self.close_window()
                    self.open_window(item["window"])
                continue
            if verdict == "watch":
                self.watch(item)
                continue
            self.say(HELP)

    def watch(self, item: dict) -> None:
        scripts = item["part"].get("play") or []
        if not scripts:
            self.say("This part names no script to watch.")
            return
        watched = self.answers["watched"].setdefault(item["key"], [])
        name = scripts[len(watched) % len(scripts)]
        out = self.folder / "watch" / f"{name}-{len(watched) + 1}"
        command = [self.python, "-B", D02_RUN, "--script", name, "--out", str(out), "--build", str(self.build)]
        self.say(f"Playing {name}; watch, and leave the window alone (about a minute).")
        out.parent.mkdir(parents=True, exist_ok=True)
        code, seconds, _ = self.run_logged(command, out.parent / f"{out.name}.log", SCRIPT_CAP_S)
        watched.append({"script": name, "exit": code, "out": self.rel(out), "seconds": seconds})
        self.save()
        self.log(f"watch/{name}", code, self.rel(out))

    def walkthrough(self, needs: str = "input") -> None:
        """The guided walk of the hand parts that need `needs` (input by default; look with --only hand-look)."""
        items = [item for item in hand_items(self.rows, needs)
                 if (self.answers["hand"].get(item["key"]) or {}).get("result") not in ANSWERED]
        order = walk_order(self.rows, items)
        windows = [window for window, _ in order if window]
        def parts(listed: list[dict], need: str) -> str:
            count = len({(item["row"], item["part"]["id"]) for item in listed})
            return f"{count} hand parts that need {need} ({len(listed)} answers)"

        self.say(f"(c) {parts(items, needs)} in {len(windows)} product windows"
                 f"{' and without a window' if order and order[-1][0] is None else ''}. A part is asked in each of "
                 f"its windows. {HELP}.")
        if needs == "input":
            looks = hand_items(self.rows, "look")
            self.say(f"    The {parts(looks, 'look')} are not walked: {MOVED_HEADING} (--only hand-look walks "
                     "them).")
        number = 0
        for window, group in order:
            self.say("")
            if window:
                number += 1
                self.say(f"=== Window {number} of {len(windows)}: {window} ({self.rows['windows'][window]['says']}), "
                         f"{len(group)} parts")
            else:
                self.say(f"=== No product window: {len(group)} parts")
            early = [item for item in group if item["part"].get("before_open")] if window else []
            for item in early:
                self.show(item)
            if window:
                if early and not self.dry:
                    try:
                        self.ask("Press Enter to open the window (start the clock as you press it). ")
                    except EOFError:
                        raise Stopped() from None
                self.open_window(window)
            for item in group:
                if item not in early:
                    self.show(item)
                self.answer(item)
            if window:
                self.close_window()

    # ---- (d) the gate parts ----------------------------------------------------------------------------------------
    def runnable_gates(self) -> list[dict]:
        """The gate parts whose rows.json entry names a gate_d02.py row, with that row's state and its row on the
        PresentMon route (presentmon_row), when the entry names one."""
        named = [item for item in gate_items(self.rows) if item["part"]["gate"].get("gate_d02_row")]
        if not named:
            return []
        sys.path.insert(0, str(ROOT / "renderer" / "shell"))
        import gate_d02  # noqa: E402  (renderer/shell; imported only when a gate part names a row)
        routes = self.route_rows() if any(item["part"]["gate"].get("presentmon_row") for item in named) else {}
        runnable = []
        for item in named:
            row, route = item["part"]["gate"]["gate_d02_row"], item["part"]["gate"].get("presentmon_row")
            if row not in gate_d02.ROWS:
                raise Refused(f"row {item['row']}: gate_d02.py has no row {row}")
            if route and route not in routes:
                raise Refused(f"row {item['row']}: presentmon_gate.py has no row {route}")
            runnable.append({**item, "gate_row": row, "route_row": route, "state": gate_d02.ROWS[row]["state"]})
        return runnable

    @staticmethod
    def route_rows() -> dict:
        """The PresentMon route's rows (tools/perf/d02/presentmon_gate.py ROWS)."""
        sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
        import presentmon_gate  # noqa: E402  (tools/perf/d02)
        return presentmon_gate.ROWS

    def wait_quiet(self) -> None:
        command = [self.python, "-B", PROBE, "--check-only"]
        limit = self.args.quiet_limit
        if self.dry:
            self.say(f"  [quiet] {self.shown(command)}, every {QUIET_STEP_S} s for up to {limit} s")
            return
        waited, elapsed = False, 0
        while True:
            result = self.run(command, cwd=str(self.root), capture_output=True, text=True)
            if result.returncode == 0:
                if waited:
                    self.log("quiet", 0, None, "quiet")
                return
            if result.returncode != 5:
                self.log("quiet", result.returncode, None, "the quiet check failed; the run goes ahead without it")
                return
            try:
                reasons = "; ".join(json.loads(result.stdout).get("reasons") or []) or "not quiet"
            except ValueError:
                reasons = "not quiet"
            if not waited:
                self.say(f"Waiting up to {limit} s for a quiet machine: {reasons}")
                waited = True
            if elapsed >= limit:
                self.log("quiet", "not-quiet", None, f"still not quiet after {limit} s, the gate goes ahead: {reasons}")
                return
            self.sleep(QUIET_STEP_S)
            elapsed += QUIET_STEP_S

    @staticmethod
    def gate_done(record: dict | None) -> bool:
        """A gate part's runs are all recorded: gate_d02.py's run, and the PresentMon route's score when it has one."""
        if not record or record.get("result") == MISSING:
            return bool(record)
        return "exit" in record and (not record.get("route_row") or (record.get("pm") or {}).get("result") in
                                     (PASS, FAIL))

    def gate_minutes(self, items: list[dict]) -> float | None:
        """presentmon_run.py's own estimates (DRAFT, from the sitting of 27 November 2026): gate_d02.py's run of the
        row's 70 s, and the PresentMon route's three cold runs."""
        try:
            sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
            import presentmon_run  # noqa: E402  (tools/perf/d02)
            minutes = 0.0
            for item in items:
                spec = presentmon_run.presentmon_gate.ROWS.get(item.get("route_row") or "", {})
                overhead = presentmon_run.OVERHEAD_MIN.get(item["state"], presentmon_run.OVERHEAD_MIN["deep-2"])
                minutes += overhead + 70 * presentmon_run.STRETCH[bool(spec.get("turns"))] / 60
                if item.get("route_row"):
                    minutes += presentmon_run.run_minutes(item["route_row"]) * D02_RUNS
            return round(minutes, 1)
        except Exception:  # an estimate only: its absence stops nothing
            return None

    def gate_todo(self) -> list[dict]:
        """The runnable gate parts whose runs are not all recorded."""
        records = self.answers["gates"]
        runnable = {item["key"]: item for item in self.runnable_gates()}
        return [runnable[item["key"]] for item in gate_items(self.rows)
                if item["key"] in runnable and not self.gate_done(records.get(item["key"]))]

    def gate_pm_todo(self, todo: list[dict]) -> list[dict]:
        """The parts of `todo` whose PresentMon route has no pass or fail recorded."""
        records = self.answers["gates"]
        return [item for item in todo if item["route_row"]
                and ((records.get(item["key"]) or {}).get("pm") or {}).get("result") not in (PASS, FAIL)]

    def d02_todo(self) -> list[dict]:
        """The D02 scenes of kind gate with no pass or fail recorded."""
        records = self.answers["d02_r5"]
        return [scene for scene in self.d02_scenes() if scene["kind"] == "gate"
                and (records.get(scene["scene"]) or {}).get("result") not in (PASS, FAIL)]

    def pm_planned(self) -> bool:
        """Whether this sitting's (d) or (e) has a PresentMon run left to do."""
        phases = self.phases()
        return bool(("gate" in phases and self.gate_pm_todo(self.gate_todo()))
                    or ("d02-r5" in phases and self.d02_todo()))

    def run_gates(self) -> None:
        records = self.answers["gates"]
        items = gate_items(self.rows)
        runnable = {item["key"]: item for item in self.runnable_gates()}
        for item in items:
            if item["key"] in runnable or item["key"] in records:
                continue
            reason = item["part"]["gate"].get("missing") or "rows.json names no gate_d02.py row for it"
            if self.dry:
                self.say(f"  [gate row {item['row']}] missing: {reason}")
                continue
            records[item["key"]] = {"row": item["row"], "part": item["part"]["id"], "result": MISSING, "note": reason,
                                    "at": utc(self.now())}
            self.save()
            self.log(f"gate/{item['key']}", "missing", None, "no gate script")
        todo = self.gate_todo()
        minutes = self.gate_minutes(todo)
        self.say(f"(d) {len(todo)} gate parts to run: gate_d02.py once, then {D02_RUNS} PresentMon cold runs each"
                 + (f", about {minutes:.0f} min unattended" if minutes else "")
                 + f"; {len(items) - len(runnable)} name no gate script.")
        if not todo:
            return
        self.owner_start()
        for item in todo:
            record = records.get(item["key"]) or {"row": item["row"], "part": item["part"]["id"],
                                                  "gate_row": item["gate_row"], "route_row": item["route_row"]}
            if "exit" not in record:
                self.run_gate_row(item, record)
        pm_todo = self.gate_pm_todo(todo)
        if not pm_todo:
            return
        folder = self.folder / "gate"
        stopped = None if self.pm_check([item["route_row"] for item in pm_todo], folder, "gate/pm-check") else \
            "presentmon_run.py check found a missing prerequisite (gate/check.log)"
        stopped = stopped or self.pm_stopped()
        if stopped:
            for item in pm_todo:
                records[item["key"]]["pm"] = {"route_row": item["route_row"], "result": NOT_RUN, "at": utc(self.now()),
                                              "note": stopped}
            self.save()
            return
        declared = self.declarations()
        for index, item in enumerate(pm_todo):
            pm = {"route_row": item["route_row"], "runs": {}} if self.dry else \
                records[item["key"]].setdefault("pm", {"route_row": item["route_row"], "runs": {}})
            label = f"gate/{item['key']}/pm"
            if self.run_pm(item["route_row"], pm, folder / f"row-{item['key']}-pm", label,
                           f"gate row {item['row']} {item['route_row']}", declared) == PM_GPU_EVENT:
                for later in pm_todo[index + 1:]:
                    records[later["key"]]["pm"] = {"route_row": later["route_row"], "result": NOT_RUN,
                                                   "note": "the gate phase's PresentMon runs stopped at a GPU driver "
                                                           "event", "at": utc(self.now())}
                self.save()
                return

    def run_gate_row(self, item: dict, record: dict) -> None:
        """gate_d02.py's one run of the part's row, after the quiet wait, into `record` (the answers' gate record)."""
        self.wait_quiet()
        out = self.folder / "gate" / f"row-{item['key']}"
        command = [self.python, "-B", GATE, "--row", item["gate_row"], "--foreground", "--out", str(out),
                   "--build", str(self.build)]
        if self.dry:
            self.say(f"  [gate row {item['row']} {item['gate_row']}] {self.shown(command)}")
            return
        out.parent.mkdir(parents=True, exist_ok=True)
        code, seconds, lines = self.run_logged(command, out.parent / f"{out.name}.log", GATE_CAP_S)
        result, why = GATE_EXITS.get(code, (FAIL, f"exit {code}"))
        line = next((text.strip() for text in reversed(lines) if text.startswith("D02_GATE")), "")
        record.update(result=result, exit=code, line=line, note=why, out=self.rel(out), seconds=seconds,
                      at=utc(self.now()))
        self.answers["gates"][item["key"]] = record
        self.save()
        self.log(f"gate/{item['key']}", code, self.rel(out), line or why)

    def owner_start(self) -> None:
        """The owner's start, once, before the first measured run of (d) or (e). What the PresentMon runs need from the
        owner comes first, while the owner is still at the machine: the two declarations, then the dry run (pm_dry),
        so that nothing waits for the owner once the unattended runs have started."""
        if self.gates_started:
            return
        self.gates_started = True
        if self.pm_planned():
            self.pm_dry(self.declarations())
        if self.dry:
            self.say("  [start] the owner's start: Enter, then the machine is left alone")
            return
        try:
            self.ask("The measured runs need a quiet machine. Press Enter to start them, then leave the machine alone "
                     "until the sitting prints its summary. ")
        except EOFError:
            raise Stopped() from None

    # ---- the PresentMon route (gate parts and ADR-D02's R5 reruns) --------------------------------------------------
    def pm_check(self, route_rows: list[str], folder: Path, step: str) -> bool:
        """presentmon_run.py check for the rows; False when it found a missing prerequisite (its log in `folder`)."""
        check = [self.python, "-B", PM_RUN, "check"] + [a for row in route_rows for a in ("--row", row)]
        if self.dry:
            self.say(f"  [PresentMon check] {self.shown(check)}")
            return True
        folder.mkdir(parents=True, exist_ok=True)
        code, _, _ = self.run_logged(check, folder / "check.log", 600)
        self.log(step, code, f"{self.rel(folder)}/check.log")
        return code == 0

    def pm_dry(self, declared: list[str]) -> None:
        """The integrator's dry run (docs/progress/1.0/adr-d02-gate-results.md "Before the sitting" step 4), before the
        owner leaves the machine: PM_DRY_ROW for a 30 s trace at PM_DRY_STATE, never evidence. It passes when its one
        run is valid and the row scores insufficient (runs=1/1, verdict=insufficient), so that a capture that fails on
        this machine shows in two minutes rather than after the unattended runs. A pass holds for a resumed sitting;
        otherwise the PresentMon runs of (d) and (e) are recorded as not run with its note (pm_stopped)."""
        build = self.rel(self.build) if self.build is not None else None
        kept = self.answers.get("pm_dry") or {}
        if kept.get("result") == PASS and kept.get("build") == build:
            return
        folder = self.folder / "pm-dry"
        command = [self.python, "-B", PM_RUN, "run", "--row", PM_DRY_ROW, "--short-trace", "--runs", "1",
                   "--state", PM_DRY_STATE]
        command += [a for value in declared for a in ("--declare", value)]
        command += ["--foreground", "--build", str(self.build), "--out-root", str(folder)]
        if self.dry:
            self.say(f"  [PresentMon dry run] {self.shown(command)}")
            return
        self.say("A two-minute PresentMon check runs first (a short trace, never evidence). Leave the machine alone "
                 "until it ends.")
        folder.mkdir(parents=True, exist_ok=True)
        code, seconds, lines = self.run_logged(command, folder / "dry-run.log", PM_DRY_CAP_S)
        line = next((text.strip() for text in reversed(lines) if text.startswith("D02_PM_GATE")), "")
        passed = {"runs=1/1", "verdict=insufficient"} <= set(line.split())
        log = f"{self.rel(folder)}/dry-run.log"
        record = {"result": PASS if passed else FAIL, "exit": code, "line": line, "log": log, "build": build,
                  "seconds": seconds, "at": utc(self.now())}
        if not passed:
            record["note"] = (f"the PresentMon dry run did not capture a valid trace ({log})" if line else
                              f"the PresentMon dry run stopped (exit {code}) before it scored a run ({log})")
        self.answers["pm_dry"] = record
        self.save()
        self.log("pm/dry-run", code, log, line or f"exit {code}")
        if passed:
            self.say("  PresentMon check passed: it captured a valid short trace.")
        else:
            self.say(f"  PresentMon check FAILED ({line or f'exit {code}'}). The PresentMon runs will not run; the "
                     f"other runs go on. Send the integrator {log}.")

    def pm_stopped(self) -> str | None:
        """The note for the PresentMon runs when the dry run did not pass (pm_dry); None when they may run."""
        if self.dry:
            return None
        record = self.answers.get("pm_dry") or {}
        if record.get("result") == PASS:
            return None
        return record.get("note") or "the PresentMon dry run did not run"

    def run_pm(self, route_row: str, record: dict, folder: Path, step: str, said: str, declared: list[str]):
        """A row's three cold runs on the PresentMon route, each after the quiet wait, then their score, into `record`
        (its "runs", then its result, line and record file); PM_GPU_EVENT when a run stopped at a GPU driver event."""
        record.setdefault("runs", {})
        stopped = False
        for number in range(1, D02_RUNS + 1):
            if str(number) in record["runs"]:
                continue
            self.wait_quiet()
            out_root = folder / f"cold-{number}"
            command = [self.python, "-B", PM_RUN, "run", "--row", route_row, "--runs", "1"]
            command += [a for value in declared for a in ("--declare", value)]
            command += ["--foreground", "--build", str(self.build), "--out-root", str(out_root)]
            if self.dry:
                self.say(f"  [{said} run {number}] {self.shown(command)}")
                continue
            folder.mkdir(parents=True, exist_ok=True)
            code, seconds, lines = self.run_logged(command, folder / f"cold-{number}.log", PM_RUN_CAP_S)
            runs = sorted(out_root.glob("*/run-1"))
            line = next((text.strip() for text in reversed(lines) if text.startswith("D02_PM_")), "")
            record["runs"][str(number)] = {"exit": code, "folder": self.rel(runs[-1]) if runs else None,
                                           "line": line, "seconds": seconds, "at": utc(self.now())}
            self.save()
            self.log(f"{step}/run-{number}", code, self.rel(runs[-1]) if runs else None, line)
            if code == PM_GPU_EVENT:
                stopped = True
                break
        if self.dry:
            score = [self.python, "-B", PM_GATE, "--row", route_row, "<run 1>", "<run 2>", "<run 3>", "--out",
                     str(folder / "pm-row.json")]
            self.say(f"  [{said} score] {self.shown(score)}")
            return None
        folders = [self.root / run["folder"] for run in record["runs"].values() if run.get("folder")]
        if not folders:
            record.update(result=FAIL, note="no run folder was written", at=utc(self.now()))
        else:
            out = folder / "pm-row.json"
            if out.exists():
                out = folder / f"pm-row-{len(list(folder.glob('pm-row*.json'))) + 1}.json"
            command = [self.python, "-B", PM_GATE, "--row", route_row, *map(str, folders), "--out", str(out)]
            code, _, lines = self.run_logged(command, folder / "score.log", 600)
            result, why = PM_EXITS.get(code, (FAIL, f"exit {code}"))
            line = next((text.strip() for text in reversed(lines) if text.startswith("D02_PM_GATE")), "")
            note = "; ".join(part for part in (why, "stopped at a GPU driver event" if stopped else None,
                                               f"{len(folders)} of {D02_RUNS} runs" if len(folders) < D02_RUNS else None)
                             if part)
            record.update(result=result, exit=code, line=line, note=note or None, record=self.rel(out),
                          at=utc(self.now()))
            self.log(step, code, self.rel(out), line or why)
        self.save()
        return PM_GPU_EVENT if stopped else None

    # ---- (e) ADR-D02's R5 reruns -----------------------------------------------------------------------------------
    def d02_scenes(self) -> list[dict]:
        return list((self.rows.get("d02_r5") or {}).get("scenes") or [])

    def d02_minutes(self, scenes: list[dict]) -> float | None:
        """presentmon_run.py's own estimate (DRAFT, from the sitting of 27 November 2026) for the scenes' runs."""
        try:
            sys.path.insert(0, str(ROOT / "tools" / "perf" / "d02"))
            import presentmon_run  # noqa: E402  (tools/perf/d02)
            return round(sum(presentmon_run.run_minutes(scene["route_row"]) * D02_RUNS for scene in scenes), 1)
        except Exception:  # an estimate only: its absence stops nothing
            return None

    def declarations(self) -> list[str]:
        """The owner's two declarations, asked once and recorded as said (presentmon_run.py --declare)."""
        if self.answers.get("declared"):
            return self.answers["declared"]
        if self.dry:
            return ["overclock=<as the owner declares>", "frame_generation=<as the owner declares>"]

        def yes(question: str) -> bool:
            while True:
                try:
                    text = self.ask(question).strip().lower()
                except EOFError:
                    raise Stopped() from None
                if text in ("y", "yes", "n", "no"):
                    return text.startswith("y")
                self.say("y or n.")

        overclock_off = yes("Is the GPU's overclock off (stock clocks)? [y/n] ")
        generation_off = yes("Is frame generation off? [y/n] ")
        declared = [f"overclock={'off' if overclock_off else 'on'}",
                    f"frame_generation={'false' if generation_off else 'true'}"]
        self.answers["declared"] = declared
        self.save()
        self.log("pm/declared", 0, None, ", ".join(declared))
        return declared

    def run_d02(self) -> None:
        records = self.answers["d02_r5"]
        part = self.rows.get("d02_r5") or {}
        for left in part.get("left_out") or []:
            scenes = ", ".join(left["scenes"]) or "no scene"
            self.say(f"  R5 row {left['r5_row']} is left out ({scenes}): {left['reason']}")
        for scene in self.d02_scenes():
            if scene["kind"] != "gate" and scene["scene"] not in records:
                if self.dry:
                    self.say(f"  [D02 {scene['scene']}] missing: {scene['missing']}")
                    continue
                records[scene["scene"]] = {"scene": scene["scene"], "route_row": scene.get("route_row"),
                                           "result": MISSING, "note": scene["missing"], "at": utc(self.now())}
                self.save()
                self.log(f"d02-r5/{scene['scene']}", "missing", None, scene["missing"])
        todo = self.d02_todo()
        minutes = self.d02_minutes(todo)
        self.say(f"(e) ADR-D02's R5 reruns: {len(todo)} scenes, {D02_RUNS} cold runs each"
                 + (f", about {minutes:.0f} min unattended" if minutes else "") + ".")
        if not todo:
            return
        folder = self.folder / "d02-r5"
        if not self.pm_check([scene["route_row"] for scene in todo], folder, "d02-r5/check"):
            for scene in todo:
                records[scene["scene"]] = {"scene": scene["scene"], "route_row": scene["route_row"],
                                           "result": NOT_RUN, "note": "presentmon_run.py check found a missing "
                                           "prerequisite (d02-r5/check.log)", "at": utc(self.now())}
            self.save()
            return
        self.owner_start()
        stopped = self.pm_stopped()
        if stopped:
            for scene in todo:
                records[scene["scene"]] = {"scene": scene["scene"], "route_row": scene["route_row"],
                                           "result": NOT_RUN, "note": stopped, "at": utc(self.now())}
            self.save()
            return
        declared = self.declarations()
        for scene in todo:
            if self.run_scene(scene, declared, folder / scene["scene"]) == PM_GPU_EVENT:
                for later in todo[todo.index(scene) + 1:]:
                    records[later["scene"]] = {"scene": later["scene"], "route_row": later["route_row"],
                                               "result": NOT_RUN, "note": "the D02 part stopped at a GPU driver event",
                                               "at": utc(self.now())}
                self.save()
                return

    def run_scene(self, scene: dict, declared: list[str], folder: Path):
        """A scene's three cold runs, each after the quiet wait, then their score; PM_GPU_EVENT when one stopped."""
        record = {"scene": scene["scene"], "route_row": scene["route_row"], "runs": {}} if self.dry else \
            self.answers["d02_r5"].setdefault(scene["scene"], {"scene": scene["scene"],
                                                               "route_row": scene["route_row"], "runs": {}})
        return self.run_pm(scene["route_row"], record, folder, f"d02-r5/{scene['scene']}", f"D02 {scene['scene']}",
                           declared)

    # ---- the summary -----------------------------------------------------------------------------------------------
    def part_result(self, row: dict, part: dict) -> tuple[str, list[str]]:
        key = f"{row['row']}.{part['id']}"
        if part["kind"] == "missing":
            return MISSING, [part["missing"]]
        if part["kind"] == "scripted":
            results, notes = [], []
            for item in scripted_items({"rows": [{"row": row["row"], "parts": [part]}]}):
                record = self.answers["scripts"].get(item["key"])
                results.append(record["result"] if record else NOT_RUN)
                if record and record["result"] != PASS:
                    notes.append(f"{item['key']}: exit {record['exit']} {record.get('line', '')}".strip())
            return combine(results), notes
        if part["kind"] == "gate":
            record = self.answers["gates"].get(key)
            if not record and not part["gate"].get("gate_d02_row"):
                return MISSING, [part["gate"].get("missing") or "rows.json names no gate_d02.py row for it"]
            if not record:
                return NOT_RUN, []
            results = [record.get("result", NOT_RUN)]
            notes = [f"gate_d02.py {record.get('gate_row')}: {record.get('line') or record.get('note')}"] \
                if record.get("line") or record.get("note") else []
            if part["gate"].get("presentmon_row") and record.get("result") != MISSING:
                pm = record.get("pm") or {}
                results.append(pm.get("result", NOT_RUN))
                if pm.get("line") or pm.get("note"):
                    notes.append(f"PresentMon {part['gate']['presentmon_row']}: "
                                 + "; ".join(text for text in (pm.get("line"), pm.get("note")) if text))
            return combine(results), notes
        results, notes = [], []
        for window in part.get("windows") or [None]:
            record = self.answers["hand"].get(key + (f"@{window}" if window else ""))
            # Owner, 9 December 2026: a look part that nobody answered is K2's wiring round 1's, not "not run".
            results.append(record["result"] if record else MOVED if part.get("needs") == "look" else NOT_RUN)
            if record and record.get("note"):
                notes.append((f"{window}: " if window else "") + record["note"])
        return combine(results), notes

    def summary(self) -> dict:
        rows, counts, by_part = [], {}, {}
        for row in self.rows["rows"]:
            parts = []
            for part in row["parts"]:
                result, notes = self.part_result(row, part)
                parts.append({"id": part["id"], "kind": part["kind"], "result": result, "notes": notes})
                by_part.setdefault(part["kind"], {}).setdefault(result, 0)
                by_part[part["kind"]][result] += 1
            result = combine(part["result"] for part in parts)
            counts.setdefault(row["kind"], {}).setdefault(result, 0)
            counts[row["kind"]][result] += 1
            rows.append({"row": row["row"], "source": row["source"], "kind": row["kind"], "result": result,
                         "parts": parts})
        results = {}
        for row in rows:
            results[row["result"]] = results.get(row["result"], 0) + 1
        return {"format": SUMMARY_FORMAT, "stamp": self.stamp, "mode": self.mode, "written": utc(self.now()),
                "evidence": ("a rehearsal of the flow on a runner without the owner's GPU: never evidence"
                             if self.mode == "rehearsal" else
                             "scripted rows: the product window on this machine (mark W), not Windows input; hand "
                             "rows: the owner's answers; gate rows: gate_d02.py's and presentmon_gate.py's records"),
                "build": self.answers.get("build"), "build_check": self.answers.get("build_check"),
                "phases": self.phases(), "rows_by_result": results, "rows_by_kind_and_result": counts,
                "parts_by_kind_and_result": by_part, "rows": rows,
                "missing": [{"row": row["row"], "notes": [note for part in row["parts"] if part["result"] == MISSING
                                                          for note in part["notes"]]}
                            for row in rows if row["result"] == MISSING],
                "moved": {"heading": MOVED_HEADING, "rule": (self.rows.get("needs") or {}).get("owner"),
                          "parts": self.moved_parts()},
                "pm_dry": self.answers.get("pm_dry"), "d02_r5": self.d02_summary()}

    def moved_parts(self) -> list[dict]:
        """The look parts that nobody answered: K2's wiring round 1's (owner, 9 December 2026)."""
        moved = []
        for row in self.rows["rows"]:
            for part in row["parts"]:
                if part["kind"] == "hand" and part.get("needs") == "look" and self.part_result(row, part)[0] == MOVED:
                    moved.append({"row": row["row"], "part": part["id"], "windows": part.get("windows") or [],
                                  "text": part["text"]})
        return moved

    def d02_summary(self) -> dict:
        records = self.answers.get("d02_r5") or {}
        scenes = []
        for scene in self.d02_scenes():
            record = records.get(scene["scene"]) or {}
            scenes.append({"scene": scene["scene"], "route_row": scene.get("route_row"), "r5_rows": scene["r5_rows"],
                           "kind": scene["kind"], "result": record.get("result", MISSING if scene["kind"] == "missing"
                                                                       else NOT_RUN),
                           "line": record.get("line"), "note": record.get("note") or scene.get("missing"),
                           "runs": len(record.get("runs") or {}), "record": record.get("record")})
        return {"source": (self.rows.get("d02_r5") or {}).get("source"), "declared": self.answers.get("declared"),
                "scenes": scenes, "left_out": list((self.rows.get("d02_r5") or {}).get("left_out") or [])}

    def write_summary(self) -> dict:
        record = self.summary()
        if self.dry:
            return record
        (self.folder / "summary.json").write_text(json.dumps(record, indent=1, ensure_ascii=False) + "\n",
                                                  encoding="utf-8")
        (self.folder / "summary.md").write_text(markdown(record), encoding="utf-8")
        return record


def cell(text: str) -> str:
    return " ".join(str(text).split()).replace("|", "\\|")


def markdown(record: dict) -> str:
    build = record.get("build") or {}
    columns = list(PRECEDENCE)
    lines = [f"# ADR-D03 device sitting {record['stamp']}", "",
             f"- Mode: {record['mode']}. Evidence: {record['evidence']}.",
             f"- Head: {str(build.get('head') or '')[:12] or 'unknown'}; build identity: "
             f"{build.get('identity') or 'unknown'}; build folder: {build.get('folder') or 'unknown'}; build check: "
             f"{record.get('build_check') or 'not run'}.",
             f"- Phases: {', '.join(record['phases'])}. Written {record['written']}."]
    dry = record.get("pm_dry")
    if dry:
        lines.append(f"- PresentMon dry run, never evidence: {dry.get('result')}; "
                     f"{cell(dry.get('line') or dry.get('note') or 'no line')}; log {dry.get('log')}.")
    lines += ["", "## Rows by kind and result", "",
              "| Kind | " + " | ".join(columns) + " | rows |", "|---|" + "---|" * (len(columns) + 1)]
    for kind, results in sorted(record["rows_by_kind_and_result"].items()):
        lines.append(f"| {kind} | " + " | ".join(str(results.get(c, 0)) for c in columns)
                     + f" | {sum(results.values())} |")
    totals = record["rows_by_result"]
    lines.append("| all | " + " | ".join(str(totals.get(c, 0)) for c in columns) + f" | {sum(totals.values())} |")
    lines += ["", "## Rows", "", "| Row | Source | Kind | Result | Parts | Notes |", "|---|---|---|---|---|---|"]
    for row in record["rows"]:
        parts = "; ".join(f"{part['id']} {part['kind']} {part['result']}" for part in row["parts"])
        notes = "; ".join(note for part in row["parts"] for note in part["notes"])
        lines.append(f"| {row['row']} | {row['source']} | {row['kind']} | {row['result']} | {cell(parts)} | "
                     f"{cell(notes)} |")
    moved = record.get("moved") or {}
    if moved.get("parts"):
        heading, rule = moved["heading"], moved.get("rule") or ""
        lines += ["", f"## {heading[0].upper()}{heading[1:]}", "",
                  (f"{rule[0].upper()}{rule[1:]}. " if rule else "") + "These parts are not run here, and they are "
                  f"not missing: their result reads \"{MOVED}\".", "", "| Row | Part | Windows | What it checks |",
                  "|---|---|---|---|"]
        for part in moved["parts"]:
            lines.append(f"| {part['row']} | {part['part']} | {', '.join(part['windows']) or 'none'} | "
                         f"{cell(part['text'])} |")
    d02 = record.get("d02_r5") or {}
    if d02.get("scenes"):
        declared = ", ".join(d02.get("declared") or []) or "not asked"
        lines += ["", "## ADR-D02's R5 reruns", "", f"Source: {d02.get('source')}. Declared: {declared}.", "",
                  "| Scene | Route row | R5 rows | Kind | Result | Runs | Line or note |", "|---|---|---|---|---|---|---|"]
        for scene in d02["scenes"]:
            lines.append(f"| {scene['scene']} | {scene['route_row']} | {', '.join(map(str, scene['r5_rows']))} | "
                         f"{scene['kind']} | {scene['result']} | {scene['runs']} | "
                         f"{cell(scene.get('line') or scene.get('note') or '')} |")
        lines.append("")
        for left in d02.get("left_out") or []:
            lines.append(f"- R5 row {left['r5_row']} left out ({', '.join(left['scenes']) or 'no scene'}): "
                         f"{left['reason']}.")
    return "\n".join(lines) + "\n"


def stop_tree(process) -> None:
    """Stops a child and the processes it started (taskkill /T on Windows, as unattended.ps1's Stop-Tree)."""
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], capture_output=True)
    else:
        process.kill()
    try:
        process.wait(timeout=30)
    except subprocess.TimeoutExpired:
        pass


def parser() -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    result.add_argument("--only", choices=ONLY,
                        help="run the build check and this phase only (hand and hand-input: the input parts; "
                             "hand-look: the look parts, which the default run leaves to K2's wiring round 1)")
    result.add_argument("--resume", metavar="STAMP", help="go on with work/d03-sitting/STAMP")
    result.add_argument("--build", help="the product build folder (default: the newest build of HEAD)")
    result.add_argument("--dry-run", action="store_true", help="print every command; create and launch nothing")
    result.add_argument("--rehearse", action="store_true",
                        help="the build check and the scripted parts only, for a GitHub Windows runner")
    result.add_argument("--skip-build-check", action="store_true",
                        help="skip phase (a); for a dry run off Windows (not a sitting's evidence)")
    result.add_argument("--quiet-limit", type=int, default=QUIET_LIMIT_S, help="the quiet-machine wait's limit, s")
    result.add_argument("--seed", type=int, help="row 2's draw (default: a random seed, recorded)")
    return result


def main(argv: list[str] | None = None, **options) -> int:
    args = parser().parse_args(argv)
    if args.rehearse and args.only:
        print("sitting: --rehearse runs the build check and the scripted parts; it takes no --only")
        return 2
    sitting = Sitting(args, **options)
    say = sitting.say
    code = 0
    started = False
    try:
        sitting.start()
        started = True
        phases = sitting.phases()
        say(f"(a) the product build of HEAD{' (skipped)' if args.skip_build_check else ''}")
        sitting.check_build()
        if "scripted" in phases:
            sitting.run_scripted()
        for phase in phases:
            if phase in HAND_NEEDS:
                sitting.walkthrough(HAND_NEEDS[phase])
        if "gate" in phases:
            sitting.run_gates()
        if "d02-r5" in phases:
            sitting.run_d02()
        sitting.log("end", 0, None, f"phases {', '.join(phases)}")
    except Refused as error:
        if started:
            sitting.log("refused", 2, None, str(error))
        else:
            say(f"sitting: {error}")
        code = 2
    except (Stopped, KeyboardInterrupt):
        if sitting.window and sitting.window.get("process") is not None and sitting.window_open():
            say(f"The product window ({sitting.window['name']}) is still open: close it with its close button.")
        sitting.save()
        sitting.log("stopped", 3, None, f"resume with --resume {sitting.stamp}")
        code = 3
    if started:
        record = sitting.write_summary()
        totals = ", ".join(f"{count} {result}" for result, count in sorted(record["rows_by_result"].items()))
        where = "nothing written (dry run)" if sitting.dry else f"{sitting.rel(sitting.folder)}/summary.md"
        say(f"sitting: {len(record['rows'])} rows: {totals}; {where}")
        if code == 3:
            say(f"sitting: go on later with: & tools\\perf\\d03\\sitting.ps1 -Resume {sitting.stamp}")
    return code


if __name__ == "__main__":
    sys.exit(main())
