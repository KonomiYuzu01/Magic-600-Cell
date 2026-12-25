"""Plays one unit, or goes on with a paused one, as its file says.

    python -B renderer/shell/k2_reference/play.py UNIT.json

The file lies in the unit's own folder, outside of every checkout and of the program's reach. The evidence and the client's files
go beside it. It holds:

    unit          the name, <run>/<task>/<number>
    channel       "paid" (M3 and M6, with ANTHROPIC_API_KEY in the environment) or "subscription"
    long          whether the unit may be paused: Ctrl+C asks for it, and a second one does not wait for the next decision
    start         the folder that fixtures.py wrote
    world         the folder in which the program runs, empty before the unit begins
    program       the program's folder
    command       how the program starts, and in `environment` what it needs besides what surroundings.py gives it
    ready         what the program has to say of itself: build, session and services
    private       the list of the person's private texts (surroundings.py)
    client        the command of Claude Code, and in `login` the folder with the sign-in made for these runs (subscription)

`{world}`, `{program}` and `{events}` stand in command and environment for the folders; each start of the program has a new folder
{events}, into which the program writes `ready.json` (driver.READY) once it takes input. The program's window opens on this
desktop and gets real input: nobody uses the machine while a unit plays.

Exit 0 if the unit finished or rests, 1 if it ended otherwise, 2 if the run stops with it. Standard library only.
"""
from __future__ import annotations

import itertools
import json
import os
import signal
import sys
import threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import cards  # noqa: E402
import check  # noqa: E402
import paid  # noqa: E402
import record  # noqa: E402
import serve  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import window  # noqa: E402
from driver import Stop, Unit  # noqa: E402

KEY = "ANTHROPIC_API_KEY"
FIELDS = {"unit": str, "channel": str, "long": bool, "start": str, "world": str, "program": str, "command": list,
          "environment": dict, "ready": dict, "private": str, "client": list, "login": str}
# What keeps the client from any tool, connector or page of its own, from asking for ours one by one, and from cutting off an answer
# with a picture.
CLIENT = {"ENABLE_TOOL_SEARCH": "false", "ENABLE_CLAUDEAI_MCP_SERVERS": "false", "CLAUDE_CODE_DISABLE_ARTIFACT": "1",
          "MAX_MCP_OUTPUT_TOKENS": "200000"}


def made(path: Path, rest=bool, api=None) -> tuple[Unit, dict]:
    """The unit of this file, with its world, its window and its evidence; and the file's fields."""
    config = check.load(path)
    if {name: type(value) for name, value in config.items()} != FIELDS or config["channel"] not in ("paid", "subscription") \
            or not (named := spend.UNIT.fullmatch(config["unit"])):
        raise Stop("fixture", "the unit's file does not hold what it has to")
    start, world, program = (Path(config[name]) for name in ("start", "world", "program"))
    task = next((task for task in check.load(HERE / "tasks.json")["tasks"] if task["id"] == named[1]), None)
    if task is None or not all(one.is_absolute() for one in (start, world, program)):
        raise Stop("fixture", "there is no such task, or a folder has no whole path")
    if config["channel"] == "paid" and not os.environ.get(KEY):
        raise Stop("fixture", f"{KEY} is not set")
    state, evidence = check.load(start / f"{named[1]}.json"), record.Evidence(path.parent / "evidence", world)
    if not evidence.rows:
        surroundings.prepare(world, start / named[1], state)

    def filled(events: Path) -> tuple[list[str], dict[str, str]]:
        def fill(text: str) -> str:
            return text.replace("{world}", str(world)).replace("{program}", str(program)).replace("{events}", str(events))
        return [fill(text) for text in config["command"]], {name: fill(text) for name, text in config["environment"].items()}

    def started() -> tuple[list[str], dict[str, str], Path, Path]:
        events = next(one for number in itertools.count(1) if not (one := world / "events" / str(number)).exists())
        events.mkdir(parents=True)
        command, added = filled(events)
        return command, surroundings.environment(world, added), world, events / "ready.json"
    search = surroundings.Search(surroundings.private(Path(config["private"])), world, program, *filled(world / "events"))
    known = {name: state.get(name) for name in ("named", "history", "practice_fixture", "state_digest", "files_digest")}
    return Unit(config["unit"], check.solver_view(task), cards.cards(task["level"]), known | {"ready": config["ready"]},
                window.Window(started, api), evidence, search, config["long"], rest), config


def play(path: Path, rest=bool) -> dict:
    unit, config = made(path, rest)
    if config["channel"] == "paid":
        return paid.play(unit, paid.channel(unit, os.environ[KEY]))
    folder = path.parent / "client"
    folder.mkdir(exist_ok=True)
    return serve.play(unit, config["client"], surroundings.environment(folder, CLIENT | {"CLAUDE_CONFIG_DIR": config["login"]}), folder)


def main(argv: list[str]) -> int:
    asked = threading.Event()

    def rest(*_: object) -> None:
        if asked.is_set():
            raise KeyboardInterrupt
        asked.set()
    path = Path(argv[0]).resolve()
    try:
        if check.load(path).get("long"):
            signal.signal(signal.SIGINT, rest)
        result = play(path, asked.is_set)
    except (Stop, record.Damaged, OSError, ValueError, KeyError) as error:
        result = {"class": "not begun", "reason": str(error), "stops_run": getattr(error, "stops_run", True)}
    print(json.dumps(result, indent=1))
    return 2 if result["stops_run"] else 0 if result["class"] in ("finished", "paused") else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
