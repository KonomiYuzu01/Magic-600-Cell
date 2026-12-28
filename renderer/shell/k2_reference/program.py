"""Lays out the folder of a program that a unit plays: one product build, the engine and the .NET runtime beside it, and the run's
customisations.

    python -B renderer/shell/k2_reference/program.py BUILD ENGINE DOTNET OUT [--overlay FOLDER]

BUILD is a folder of build_product.py, ENGINE the engine's own folder, DOTNET a .NET 10 folder. A unit's environment knows no program of
the machine, so that the runtime has to lie in the program's own folder (unit.py names it in DOTNET_ROOT). What only the build needed stays out: its logs and records name
the folders, and so the person, that it was made in, and a unit may not hold a private text. The last line of stdout is the build's
name. Standard library only.
"""
from __future__ import annotations

import argparse
import json
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import facts  # noqa: E402
import surroundings  # noqa: E402
from driver import Stop  # noqa: E402

BUILD, ENGINE, RUNTIME = "build", "engine", "runtime"
CORE = "shared/Microsoft.NETCore.App"
RECORD = "product.json"
LEFT_OUT = frozenset({"logs", RECORD, "native/CMakeFiles", "native/CMakeCache.txt", "native/build.ninja", "native/cmake_install.cmake",
                      "shell/build.json", "shell/dotnet", "shell/logs", "shell/project/.godot/mono/temp/obj"})


def make(build: Path, engine: Path, dotnet: Path, out: Path, overlay: Path | None = None, private: Path | None = None) -> dict:
    """The facts of the program in the new folder `out`. A folder in which a private text stands is not left behind as if it were one."""
    build, engine, dotnet, out = build.resolve(), engine.resolve(), dotnet.resolve(), out.resolve()
    if out.exists():
        raise Stop("fixture", "the program's folder is there already")
    if not any(path.suffix.lower() == ".exe" and "console" not in path.name.lower() for path in engine.glob("*")):
        raise Stop("fixture", "the engine's folder holds no engine")
    if not list(dotnet.glob("host/fxr/10.*/hostfxr*")) or not list(dotnet.glob(f"{CORE}/10.*")):
        raise Stop("fixture", "the .NET folder holds no .NET 10 runtime")

    def built(folder: str, names: list[str]) -> list[str]:
        return [name for name in names if (Path(folder) / name).relative_to(build).as_posix() in LEFT_OUT]

    shutil.copytree(build, out / BUILD, ignore=built)
    shutil.copytree(engine, out / ENGINE, ignore=lambda _, names: [name for name in names if name.lower().endswith("_console.exe")])
    try:  # the program opens no session without this record; where the machine keeps its engine is not a part of it
        record = json.loads((build / RECORD).read_text(encoding="utf-8"))
        kept = {name: record[name] for name in ("format", "identity", "head", "dirty", "parts")}
    except (OSError, ValueError, KeyError, TypeError):
        raise Stop("fixture", "the build has no record") from None
    (out / BUILD / RECORD).write_text(json.dumps(kept, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    for part in ("host/fxr", CORE):
        shutil.copytree(dotnet / part, out / RUNTIME / part)
    if overlay is None:
        (out / facts.OVERLAY).mkdir()
    else:
        shutil.copytree(overlay, out / facts.OVERLAY)
    found = facts.read(out)
    if places := surroundings.Search(surroundings.private(private), out, {}).first:
        shutil.rmtree(out)
        raise Stop("private text in reach", "; ".join(places[:20]))
    return found


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Lay out the folder of a program that a unit plays.")
    parser.add_argument("build", type=Path)
    parser.add_argument("engine", type=Path)
    parser.add_argument("dotnet", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--overlay", type=Path, default=None, help="the run's customisations; without it an empty folder")
    parser.add_argument("--private", type=Path, default=None, help="a list of further private texts, one a line")
    given = parser.parse_args(argv)
    try:
        print(make(given.build, given.engine, given.dotnet, given.out, given.overlay, given.private)["build"])
    except (Stop, OSError) as error:
        print(f"program: {': '.join(map(str, error.args))}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
