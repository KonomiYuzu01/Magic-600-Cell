"""Packs all that a run needs on another machine into one new folder, which begins to play with one command there (packet.md, section 14; start.py).

    python -B renderer/shell/k2_reference/pack.py OUT --run run2 --program FOLDER --starts FOLDER --client EXE --judge EXE
        [--private FILE] [--python FOLDER] [--unit TASK/NUMBER/safe|named ...] [--carry]

FOLDER is what program.py laid out, and what fixtures.py made; EXE are Claude Code and c600-k2-judge, and FILE is the list of the person's private texts.
OUT gets

    go.cmd        the one command, and in HOW.txt what a person has to know of it
    python        the Python that this machine has, without what nobody needs: the version that the lock names
    driver        of this checkout the modules that start.py needs, and the files that they read, each at its place; and `packed.json`
    program       the program with its engine and runtime
    starts        the start states of these units alone, each with its record: no hidden one, no reference script, no word of a solution
    client        Claude Code
    judge         the judge, and beside it the files of the model that it reads

`packed.json` names the run, its units, the time and the digest of each file, so that the other machine can say whether all of it has arrived. Nothing in the folder
names this machine, its person or a folder of it: every file is searched for that, and a folder in which something is found does not stay. The paths of
the units are made on the other machine. Standard library only.
"""
from __future__ import annotations

import argparse
import ast
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import cards  # noqa: E402
import check  # noqa: E402
import facts  # noqa: E402
import fixtures  # noqa: E402
import judge_runs  # noqa: E402
import play  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
from driver import Stop, fault  # noqa: E402

FORMAT = "m600-k2-packed/1"
LIST = "packed.json"
FIRST = ("start", "relay")  # relay.py is started by its path, and nobody imports it
# play.py imports the one for a rehearsal alone, and its words are those of the reference solutions; cards.py imports the other if no cards.json is there
NEVER = ("rehearse", "solve_test")
READ = ("feel.json", "tasks.json", "long_units.json", "tools.json", "solver_prompt.md", "handover.md")
SAFE = ("M4", "M6", "M8", "M10")  # in safe mode the first time, and the second time the other ones (packet.md, section 9)
SPARE = ("test", "idlelib", "tkinter", "turtledemo", "ensurepip", "venv", "site-packages", "__pycache__")  # of Python's library
AROUND = (HERE, HERE.parent, HERE.parent.parent / "acceptance", HERE.parent.parent / "core")  # where the modules lie: each takes the next ones onto the path
COMMAND = """@echo off
"%~dp0python\\python.exe" -E -s -B "%~dp0driver\\renderer\\shell\\k2_reference\\start.py" %*
if "%~1"=="" pause
"""  # as go.cmd: `start` is a word of the command line's own
HOW = """This folder holds all that a run needs. Put it at the top of a drive, with a short plain name, and not in your user folder: run2 on drive C, for example.

Open a terminal in this folder (right click, "Open in Terminal") and type:

  .\\go             plays. The first time it checks that everything has arrived, lays the units out, and says what this machine lacks.
                   When nothing is lacking, it opens the program once by itself to see whether it runs here, and then the first unit begins.
                   The same command goes on after every stop, whatever the reason was.
  .\\go check       only says what this machine lacks
  .\\go signin      opens Claude Code with a sign-in folder of its own. Sign in there yourself, with /login, and close it again.
  .\\go state       says in one line how the run stands, from a second terminal too
  .\\go rest        asks for a pause. It comes after the next decision, and nothing is lost. Ctrl+C in the run's terminal does the same.
  .\\go again M7-1  lays a short unit out once more, under a new number, if neither the solver nor the program ended it. Both stay on the record.
  .\\go judge       says which of the short units that are over have passed

If the run may go on over the API while the quota is used up, type $env:ANTHROPIC_API_KEY = Read-Host in the terminal before `.\\go`, and then the key:
so it stands in that terminal alone, and in no file and no history.
private.txt, which the first start makes, is for the names and addresses that nobody may read in the evidence: one in each line.
Leave the machine alone while a unit plays: the input is real, and your own keys would go into the program.
Keep the scale and the size of the screen as they were at the first start, and plug no other screen in.
"""


JUDGES = "research/jumbling/fixtures/wj-I_a.json"  # the menu of the jumbling puzzle, which the judge reads beside the model


def units_of(run: str) -> list[dict]:
    """The units of run 2 in their order: each short task in each mode, and then the two long ones. Another run names its own."""
    if run != "run2":
        raise Stop("fixture", "only the units of run2 are known; name those of another run with --unit")
    short = [{"task": f"M{number}", "number": turn, "safe": (f"M{number}" in SAFE) == (turn == 1)} for turn in (1, 2) for number in range(1, check.TASK_COUNT + 1)]
    return short + [{"task": name, "number": 1, "safe": False} for name in check.LONG_IDS]


def modules(first: tuple[str, ...] = FIRST) -> list[Path]:
    """The modules of the checkout that these need, one through another."""
    found, asked = {}, list(first)
    while asked:
        name = asked.pop()
        path = next((path for folder in AROUND if (path := folder / f"{name}.py").is_file()), None)
        if path is None or path in found or name in NEVER:
            continue
        found[path] = tree = ast.parse(path.read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            asked += [one.name for one in node.names] if isinstance(node, ast.Import) else [node.module] if isinstance(node, ast.ImportFrom) and not node.level else []
    return sorted(found)


def read_by_them() -> list[Path]:
    """The files of the checkout that these modules read while a unit is laid out, plays and is judged."""
    kernel = facts.KERNEL / "src" / "lib.rs"
    return [*(HERE / name for name in READ), kernel, *facts.sources(kernel.read_text(encoding="utf-8")).values(), check.ROOT / "rust" / "Cargo.toml",
            *(check.ROOT / place for place in facts.TABLES.values())]


def python(base: Path, out: Path) -> None:
    """Copies the Python of this machine, if it is the one that the lock names, and starts the copy."""
    wanted = next(tool["python"]["version"] for tool in check.load(check.ROOT / "tools" / "toolchain.lock.json")["tools"] if tool["id"] == "engine-python")
    out.mkdir()
    for path in base.iterdir():
        if path.is_file() and path.suffix.lower() in (".exe", ".dll") or path.name == "LICENSE.txt":
            shutil.copyfile(path, out / path.name)
    spare = lambda _, names: [name for name in names if name in SPARE or name.endswith(".pyc")]  # noqa: E731
    for name in ("DLLs", "Lib"):
        shutil.copytree(base / name, out / name, ignore=spare)
    done = subprocess.run([str(out / "python.exe"), "-E", "-s", "-B", "-c", "import ctypes, platform, ssl, sys; print(platform.python_version(), sys.prefix)"],
                          capture_output=True, text=True, encoding="utf-8", stdin=subprocess.DEVNULL, cwd=out)
    if done.stdout.split(" ", 1) != [wanted, f"{out}\n"]:
        raise Stop("fixture", f"the copied Python does not say that it is the {wanted} of its own folder")


def runtime(base: Path, out: Path) -> None:
    """Lays the C runtime beside each program and library that Rust made, in the folder of the program and in the judge's. They need it, a new Windows
    does not have it, and this Python brings the same file."""
    made = [path for part in ("program", "judge") for path in (out / part).rglob("*") if path.suffix.lower() == ".exe" or path.name.startswith("c600") and path.suffix.lower() == ".dll"]
    for folder in sorted({path.parent for path in made}):
        for path in sorted(base.glob("vcruntime140*.dll")):
            if not (folder / path.name).exists():
                shutil.copyfile(path, folder / path.name)


def listing(out: Path) -> dict[str, str]:
    """The digest of each file in the folder but the list itself."""
    return {name: digest for name, digest in surroundings.contents(out).items() if name != f"driver/{LIST}"}


def make(out: Path, run: str, program: Path, starts: Path, client: Path, judge: Path, private: Path | None = None, base: Path | None = None,
         units: list[dict] | None = None, carry: bool = False, clock=time) -> dict:
    """Makes the folder, and answers its list. What could not be made whole is not left behind."""
    out, units = out.resolve(), units or units_of(run)
    play.named_run(run)
    if out.exists() or out.is_relative_to(check.ROOT):
        raise Stop("fixture", "the folder is there already, or it lies inside the checkout")
    words = run if run in check.LONG_RUNS else "run2"
    tasks = {task["id"]: task for doc in (check.of_run(check.load(HERE / "tasks.json"), words), check.load_long(run=words)) for task in doc["tasks"]}
    if unknown := [one["task"] for one in units if one["task"] not in tasks]:
        raise Stop("fixture", f"there is no task {unknown[0]}")
    if run in spend.FORMAL and (empty := sorted({one["task"] for one in units if None in tasks[one["task"]]["limits"].values()})):
        raise Stop("fixture", f"the owner has not decided the limits of {' and '.join(empty)} yet")
    if (program / play.NAMED).exists():
        raise Stop("fixture", "this program's folder belongs to a run already: lay out a new one with program.py")
    facts.judge(judge, found := facts.read(program))
    try:
        out.mkdir(parents=True)
        for path in [*modules(), *read_by_them()]:
            place = out / "driver" / path.relative_to(check.ROOT)
            place.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, place)
        (out / "driver" / cards.WRITTEN.relative_to(check.ROOT)).write_text(
            json.dumps({level: cards.cards(level) for level in check.LEVELS}, indent=1) + "\n", encoding="utf-8", newline="\n")
        shutil.copytree(program, out / "program")
        for state in sorted({tasks[one["task"]].get("start", one["task"]) for one in units}):
            shutil.copytree(starts / state, out / "starts" / state)
            shutil.copyfile(starts / f"{state}.json", out / "starts" / f"{state}.json")
            if fixtures.digest(out / "starts" / state) != check.load(out / "starts" / f"{state}.json").get("files_digest"):
                raise Stop("fixture", f"the start state {state} is not the one of its record")
        for name, path in (("client/claude.exe", client), ("judge/c600-k2-judge.exe", judge)):
            (out / name).parent.mkdir()
            shutil.copyfile(path, out / name)
        for name in (*check.load(check.ROOT / "assets" / "manifest.json")["files"], "assets/manifest.json", JUDGES):
            (out / "judge" / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(check.ROOT / name, out / "judge" / name)
        python(base or Path(sys.base_prefix), out / "python")
        runtime(base or Path(sys.base_prefix), out)
        judge_runs.fits(out / "judge" / "c600-k2-judge.exe", out / "program", found)
        (out / "go.cmd").write_text(COMMAND, encoding="ascii", newline="\r\n")
        (out / "HOW.txt").write_text(HOW, encoding="ascii", newline="\r\n")
        here = [str(path) for path in {out, program.resolve(), starts.resolve(), client.resolve().parent, judge.resolve().parent, Path(sys.prefix), Path(sys.base_prefix)}]
        if places := surroundings.Search([*surroundings.private(private), *here], out, {}).first:
            raise Stop("private text in reach", "; ".join(places[:20]))
        made = {"format": FORMAT, "run": run, "units": units, "carry": carry or run == "run2", "at": int(clock.time()), "files": listing(out)}
        (out / "driver" / LIST).write_text(json.dumps(made, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    except BaseException:
        shutil.rmtree(out, ignore_errors=True)
        raise
    return made


def named(text: str) -> dict:
    task, number, mode = text.split("/")
    if mode not in ("safe", "named") or not number.isdecimal():
        raise ValueError(text)
    return {"task": task, "number": int(number), "safe": mode == "safe"}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Packs a run for another machine.")
    parser.add_argument("out", type=Path)
    parser.add_argument("--run", required=True)
    for name in ("program", "starts", "client", "judge"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--private", type=Path)
    parser.add_argument("--python", type=Path)
    parser.add_argument("--unit", type=named, action="append")
    parser.add_argument("--carry", action="store_true", help="for a trial: it may go on over the API as run 2 does")
    given = parser.parse_args(argv)
    try:
        made = make(given.out, given.run, given.program, given.starts, given.client, given.judge, given.private, given.python, given.unit, given.carry)
    except (Stop, OSError, spend.Refused) as error:
        print(f"pack: {fault(error)}", file=sys.stderr)
        return 1
    print(f"packed {given.run}: {len(made['units'])} units, {len(made['files'])} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
