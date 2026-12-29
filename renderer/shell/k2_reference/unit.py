"""Builds a unit's config file and disjoint folders for play.py.

    python -B renderer/shell/k2_reference/unit.py TASK --program FOLDER --out FOLDER [--start FOLDER] [--private FILE]

Safe mode for M4, M6, M8, and M10; named overlay for the others. Each M600_* name is set in one place only:
play.OURS by play.py, M600_EVIDENCE by private_record.py, and the program paths below here. Standard library only.
"""
from __future__ import annotations

import argparse
import json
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


def session_id(start_dir: Path, task_id: str, state: dict) -> str:
    journal = start_dir / task_id / "session" / JOURNAL
    if journal.is_file() and (found := private_record.solve(journal.read_bytes()).get("session")):
        return str(found)
    return str(state.get("ready", {}).get("session") or state.get("session") or task_id)


def make(task_id: str, program: Path, out: Path, *, channel: str = "script", name: str | None = None,
         start: Path | None = None, safe: bool | None = None, private: Path | None = None,
         client: list[str] | None = None, login: str = "", long: bool = False,
         services: list[str] | None = None) -> Path:
    """Creates disjoint unit/, worlds/, and records/ folders and unit.json validated by play.read."""
    if not any(t["id"] == task_id for t in check.load(HERE / "tasks.json")["tasks"]):
        raise Stop("fixture", f"unknown task: {task_id}")
    program, out = program.resolve(), out.resolve()
    if out.is_relative_to(check.ROOT) or out.exists() and any(out.iterdir()):
        raise Stop("fixture", "the output folder lies inside the checkout or is not empty")
    unit_name = name or (f"rehearse/{task_id}/1" if channel == "script" else "")
    if (channel == "script") != unit_name.startswith("rehearse/"):
        raise Stop("fixture", "channel script and rehearse/<task>/<n> names go together")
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
        records, missing = fixtures.make(fixtures.BINARY, start_dir, (task_id,))
        if missing or task_id not in records:
            raise Stop("fixture", f"start state not made for {task_id}")
    else:
        start_dir = start.resolve()
    if private is None:
        private_path = out / "config" / "private.txt"
        private_path.parent.mkdir(parents=True, exist_ok=True)
        private_path.write_text("", encoding="utf-8", newline="\n")
    else:
        private_path = private.resolve()
    state = check.load(start_dir / f"{task_id}.json")
    env = {k: f"{{program}}/{build_rel}/{v}" for k, v in FIXED_ENV.items()} | {"M600_CHROME": "1", "M600_RUN_ID": unit_name}
    if (program / RUNTIME).is_dir():  # program.py lays it there; a unit's environment finds no other
        env["DOTNET_ROOT"] = f"{{program}}/{RUNTIME}"
    if set(env) & (set(play.OURS) | {private_record.VARIABLE}):
        raise Stop("fixture", "duplicate M600_* environment variable")
    config = {
        "unit": unit_name, "channel": channel, "long": bool(long),
        "start": str(start_dir), "world": str(worlds_dir / "world"), "program": str(program),
        "command": [f"{{program}}/{exe_rel}", "--path", f"{{program}}/{build_rel}/{build_product.PROJECT}",
                    "--rendering-driver", "d3d12", "--render-thread", "safe",
                    "--windowed", "--resolution", "1280x720", "--log-file", play.LOG],
        "environment": env, "safe": (task_id in SAFE) if safe is None else bool(safe),
        "ready": {"session": session_id(start_dir, task_id, state), "services": list(SERVICES if services is None else services)},
        "private": str(private_path), "client": list(client or []), "login": str(login),
        "record": {"folder": str(records_dir)},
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
    parser.add_argument("--unit", default=None)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--safe", action="store_true")
    mode.add_argument("--overlay", action="store_true")
    args = parser.parse_args(argv)
    try:
        path = make(args.task, args.program, args.out, channel=args.channel, name=args.unit,
                    start=args.start, safe=True if args.safe else False if args.overlay else None, private=args.private)
    except Exception as error:
        print(f"unit: {error}", file=sys.stderr)
        return 1
    print(path.name)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
