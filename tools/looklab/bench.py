"""The bench of the six styles (docs/progress/1.0/k2-style-format.md, row S3): every part in each of its states and three sizes, in one style.

  python tools/looklab/bench.py <folder> build                              stage and compile Look Lab once in a folder outside the checkout
  python tools/looklab/bench.py <folder> run style=paper out=<folder> ...   on the graphics card: pictures, costs, the whole window (frame=1), or a page that stays (show=1)
  python tools/looklab/bench.py <folder> run style=graphite plays=1 out=<folder>   every play of the style, counted as in the program; plays=0.1 is a tenth of the speed
  python tools/looklab/bench.py <folder> check [k2-bench-state]             without a card: every page is built and every part moves; with plays=1 every play comes to its end
  python tools/looklab/bench.py <folder> mode <mode> [card] [fault]         any other check of app/Entry.cs, such as k2-baker

What `run` can be asked stands at BenchAsks in app/Chrome/Model/Style/Bench.cs. Pictures, costs and drawings never go into the repository.
Godot is the one that check.py finds (LOOKLAB_GODOT names another). M600_DOTNET_TARGETS names a file of MSBuild targets for a machine that has another SDK.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check


def environment(folder):
    if not (folder / "appdata").is_dir():
        folder.mkdir(parents=True, exist_ok=True)
        env = check.child_env(folder)
    else:
        env = check.scoped_env()
        for key in ("DOTNET_CLI_HOME", "NUGET_PACKAGES", "NUGET_HTTP_CACHE_PATH", "NUGET_PLUGINS_CACHE_PATH", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"):
            env[key] = str(folder / key.lower())
        for key in ("DOTNET_CLI_TELEMETRY_OPTOUT", "DOTNET_NOLOGO", "DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "MSBUILDDISABLENODEREUSE", "DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER", "PYTHONDONTWRITEBYTECODE"):
            env[key] = "1"
        env.update(DOTNET_ADD_GLOBAL_TOOLS_TO_PATH="0", NUGET_FALLBACK_PACKAGES="", LOOKLAB_TEMP_ROOT=str(folder), LOOKLAB_PYTHON=sys.executable)
    env["DOTNET_CLI_UI_LANGUAGE"] = "en"
    if root := os.environ.get("DOTNET_ROOT"):
        env["DOTNET_ROOT"], env["PATH"] = root, root + os.pathsep + env["PATH"]
    return env


def build(folder, env, godot):
    stage = folder / "stage"
    fresh = not stage.is_dir()
    if fresh:
        check.stage_project(folder, godot.parent / "GodotSharp/Tools/nupkgs", "LookLabBench")
    else:
        sources = dict(check.staged_sources())
        for old in [path for name in ("app", "core") for path in (stage / name).rglob("*.cs")]:
            inside = old.relative_to(stage)
            if inside.as_posix() not in sources and not {"obj", ".godot", "bin"} & set(inside.parts):
                old.unlink()
        for name, source in sources.items():
            target = stage / name
            if name != "app/project.godot" and not (target.is_file() and target.read_bytes() == source.read_bytes()):
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, target)
    targets = os.environ.get("M600_DOTNET_TARGETS")
    for step in (["restore", "--configfile", str(stage / "nuget.config")], ["build", "--no-restore", "-c", "Debug", "-nologo"]):
        command = [shutil.which("dotnet", path=env["PATH"]) or "dotnet", step[0], str(stage / "app/LookLab.csproj"), *step[1:], "-nodeReuse:false", "-p:UseSharedCompilation=false"]
        done = subprocess.run(command + ([f"-p:BeforeTargetFrameworkInferenceTargets={targets}"] if targets else []), cwd=stage, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode:
            print("\n".join(sorted({line.strip()[:300] for line in done.stdout.splitlines() if "error" in line})[:15]))
            raise SystemExit(f"FAIL: dotnet {step[0]}")
    if fresh:
        check.godot_run(godot, stage, folder, env, ["--headless", "--import"])
    print("PASS: the bench is built in", folder)


def main(argv):
    if len(argv) < 2 or argv[1] not in ("build", "run", "check", "mode"):
        raise SystemExit(__doc__)
    folder, what, rest = Path(argv[0]).resolve(), argv[1], argv[2:]
    if folder.is_relative_to(check.ROOT):
        raise SystemExit("FAIL: the folder of the bench stands outside the checkout")
    env, godot = environment(folder), check.find_godot(os.environ)
    if what == "build":
        return build(folder, env, godot)
    card = what == "run" or "card" in rest
    mode, faults = (rest[0], [one for one in rest[1:] if one != "card"]) if what == "mode" else ("k2-bench", [one for one in rest if one.startswith("k2-bench-")])
    env["M600_BENCH"] = " ".join(one for one in rest if "=" in one or what == "run" and one not in faults)
    arguments = [*(["--rendering-driver", "d3d12"] if card else ["--headless"]), "--", str(check.ROOT), str(folder), mode, *faults]
    check.godot_run(godot, folder / "stage", folder, env, arguments, graphics=card, timeout=3600 if "show=1" in rest or any(one.startswith("plays=") for one in rest) else 230, **({"expected_failure": faults[0]} if faults else {}))


if __name__ == "__main__":
    main(sys.argv[1:])
