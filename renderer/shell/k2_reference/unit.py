"""Builds a unit's config file and disjoint folders for play.py.

    python -B renderer/shell/k2_reference/unit.py TASK --program FOLDER --out FOLDER [--start FOLDER] [--private FILE]
        [--channel subscription --unit RUN/TASK/N --client PART... --login FOLDER] [--service NAME...]

ES and EJ come from long_units.json, are `long` by themselves, play on the subscription only and begin on the state that their `start`
names. The unit gets a folder `start` with that one state, copied and held against its record, because fixtures.py writes the hidden states
of EJ beside the visible one: the unit's file then names no folder that holds a hidden one, and play.py refuses such a folder.

Safe mode for M4, M6, M8, and M10; named overlay for the others. Each M600_* name is set in one place only:
play.OURS by play.py, M600_EVIDENCE by private_record.py, and the program paths below here. Standard library only.
"""
from __future__ import annotations

import argparse
import json
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import build_product  # noqa: E402
import check  # noqa: E402
import facts  # noqa: E402
import fixtures  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import spend  # noqa: E402
from driver import Stop  # noqa: E402
from program import RUNTIME  # noqa: E402
from record import JOURNAL  # noqa: E402

SAFE = frozenset({"M4", "M6", "M8", "M10"})
SERVICES = ["documents", "modules", "provenance", "recording", "views"]
FIXED_ENV = {
    "M600_CORE_DLL": build_product.CORE_DLL, "M600_HOST_DLL": build_product.HOST_DLL,
    "M600_EDITOR_DLL": build_product.EDITOR_DLL, "M600_RUNTIME": build_product.RUNTIME,
    "M600_ASSETS": build_product.ASSETS, "M600_TWIST_MENU": build_product.MENU,
}


def find_engine(program: Path, build_dir: Path) -> Path:
    exes = [p for p in sorted(program.rglob("*.exe")) if p.is_file() and not p.is_relative_to(build_dir)]
    if not exes:
        raise Stop("fixture", "the program's folder holds no executable")
    godot = [p for p in exes if "godot" in p.name.lower() and "console" not in p.name.lower()]
    return godot[0] if godot else exes[0]


def alone(given: Path, state: str, out: Path) -> Path:
    """A folder for the unit that holds this one start state of the folder `given`, and no other one that lies there."""
    given = given.resolve()
    if out.is_relative_to(given):
        raise Stop("fixture", "the output folder lies among the start states")
    if not (given / state).is_dir() or not (given / f"{state}.json").is_file():
        raise Stop("fixture", f"the start state {state} is not there")
    place = out / "start"
    shutil.copytree(given / state, place / state)
    shutil.copyfile(given / f"{state}.json", place / f"{state}.json")
    if fixtures.digest(place / state) != check.load(place / f"{state}.json").get("files_digest"):
        raise Stop("fixture", "the start state is not the one of its record")
    return place


def session_id(start_dir: Path, task_id: str, state: dict) -> str:
    journal = start_dir / task_id / "session" / JOURNAL
    if journal.is_file() and (found := private_record.solve(journal.read_bytes()).get("session")):
        return str(found)
    return str(state.get("ready", {}).get("session") or state.get("session") or task_id)


def make(task_id: str, program: Path, out: Path, *, channel: str = "script", name: str | None = None,
         start: Path | None = None, safe: bool | None = None, private: Path | None = None,
         client: list[str] | None = None, login: str = "", long: bool | None = None,
         services: list[str] | None = None, words: str | None = None) -> Path:
    """Creates disjoint unit/, worlds/, and records/ folders and unit.json validated by play.read."""
    is_long = task_id in check.LONG_IDS
    pool = check.load_long() if is_long else check.load(HERE / "tasks.json")
    task = next((task for task in pool["tasks"] if task["id"] == task_id), None)
    if task is None:
        raise Stop("fixture", f"unknown task: {fixtures.label(task_id)}")
    if long is not None and bool(long) != is_long:
        raise Stop("fixture", f"`long` must be {'true' if is_long else 'false'} for {task_id}")
    if is_long and channel != "subscription":
        raise Stop("fixture", f"{task_id} uses the subscription channel only")
    start_id = task.get("start", task_id)
    program, out = program.resolve(), out.resolve()
    if out.is_relative_to(check.ROOT) or out.exists() and any(out.iterdir()):
        raise Stop("fixture", "the output folder lies inside the checkout or is not empty")
    unit_name = name or (f"rehearse/{task_id}/1" if channel == "script" else "")
    if (channel == "script") != unit_name.startswith("rehearse/"):
        raise Stop("fixture", "channel script and rehearse/<task>/<n> names go together")
    if not (named := spend.UNIT.fullmatch(unit_name)) or named[1] != task_id:
        raise Stop("fixture", f"the unit needs a name of its own, <run>/{task_id}/<number>")
    facts.read(program)
    build_dir = next(p for p in program.rglob(Path(build_product.HOST_DLL).name) if p.is_file()).parents[1]
    build_rel = build_dir.relative_to(program).as_posix()
    exe_rel = find_engine(program, build_dir).relative_to(program).as_posix()
    unit_dir, worlds_dir, records_dir = out / "unit", out / "worlds", out / "records"
    for folder in (unit_dir, worlds_dir, records_dir):
        folder.mkdir(parents=True, exist_ok=True)
    if start is None:
        start_dir = out / "start"
        start_dir.mkdir(parents=True, exist_ok=True)
        records, missing = fixtures.make(fixtures.BINARY, start_dir, (start_id,))
        if missing or start_id not in records:
            raise Stop("fixture", f"start state not made for {task_id}")
    else:
        start_dir = alone(start, start_id, out) if is_long else start.resolve()
    if private is None:
        private_path = out / "config" / "private.txt"
        private_path.parent.mkdir(parents=True, exist_ok=True)
        private_path.write_text("", encoding="utf-8", newline="\n")
    else:
        private_path = private.resolve()
    state = check.load(start_dir / f"{start_id}.json")
    env = {k: f"{{program}}/{build_rel}/{v}" for k, v in FIXED_ENV.items()} | {"M600_CHROME": "1", "M600_RUN_ID": unit_name}
    if (program / RUNTIME).is_dir():  # program.py lays it there; a unit's environment finds no other
        env["DOTNET_ROOT"] = f"{{program}}/{RUNTIME}"
    if set(env) & (set(play.OURS) | {private_record.VARIABLE}):
        raise Stop("fixture", "duplicate M600_* environment variable")
    config = {
        "unit": unit_name, "channel": channel, "long": is_long,
        "start": str(start_dir), "world": str(worlds_dir / "world"), "program": str(program),
        "command": [f"{{program}}/{exe_rel}", "--path", f"{{program}}/{build_rel}/{build_product.PROJECT}",
                    "--rendering-driver", "d3d12", "--render-thread", "safe",
                    "--windowed", "--resolution", "1280x720", "--log-file", play.LOG],
        "environment": env, "safe": (task_id in SAFE) if safe is None else bool(safe),
        "ready": {"session": session_id(start_dir, start_id, state), "services": list(SERVICES if services is None else services)},
        "private": str(private_path), "client": list(client or []), "login": str(login),
        "record": {"folder": str(records_dir)}, **({"words": words} if words else {}),
    }
    unit_path = unit_dir / "unit.json"
    unit_path.write_text(json.dumps(config, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    play.read(unit_path)
    return unit_path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Make a unit file and folders for play.py.")
    parser.add_argument("task")
    parser.add_argument("--program", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--start", type=Path, default=None)
    parser.add_argument("--private", type=Path, default=None)
    parser.add_argument("--channel", default="script", choices=("script", "paid", "subscription"))
    parser.add_argument("--unit", default=None, help="<run>/<task>/<number>; only a rehearsal has one without it")
    parser.add_argument("--client", action="append", default=[], help="Claude Code's command, once for each part of it")
    parser.add_argument("--login", default="", help="the folder with the sign-in made for these runs")
    parser.add_argument("--service", action="append", default=None, help="a service that the program has to name, once for each")
    parser.add_argument("--words", default=None, choices=check.LONG_RUNS, help="for a trial: the formal run whose words and limits it has")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--safe", action="store_true")
    mode.add_argument("--overlay", action="store_true")
    args = parser.parse_args(argv)
    try:
        path = make(args.task, args.program, args.out, channel=args.channel, name=args.unit,
                    start=args.start, safe=True if args.safe else False if args.overlay else None, private=args.private,
                    client=args.client, login=args.login, services=args.service, words=args.words)
    except Exception as error:
        print(f"unit: {error}", file=sys.stderr)
        return 1
    print(path.name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
