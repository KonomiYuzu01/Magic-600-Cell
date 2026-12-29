"""Offline core checks and isolated Godot lanes (standard library only)."""
from pathlib import Path
import hashlib
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from uuid import uuid4
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parents[2]
LAB = Path("tools/looklab")
GODOT_EXE = "Godot_v4.7.2-stable_mono_win64_console.exe"
GODOT_VERSION = "4.7.2.stable.mono"
BUILD_TIMEOUT = 180
# The window's own tests: 88 s to 178 s for 1,350 to 1,425 tests on GitHub's runners on 28 December 2026, and one
# runner had not finished after 180 s. The limit is about three times the slowest finished run.
TEST_TIMEOUT = 600
GODOT_TIMEOUT = 120
# App runs report their directories from an autoload as they start.
DIRECTORY_TIMEOUT = 20
# The editor import reports only when the editor loads its plugins: after it has started .NET, generated its theme
# and help cache in the run's fresh config folders and scanned the staged project. From the start of the process:
# 5.5 s and 6.7 s on two cold windows-2025 runners and 2.7 to 20.0 s on the owner's laptop, the slowest while other
# sessions built (1 December 2026); one cold runner on 30 November had not finished after 20.5 s. App runs report
# within 0.7 s. The import's limit is four times the slowest finished report, inside the run's own GODOT_TIMEOUT.
IMPORT_DIRECTORY_TIMEOUT = 90
DIRECTORIES = {"user", "config", "data", "cache"}
# Where Godot keeps those folders off Windows, and each one's default under the home folder.
XDG_HOMES = ("XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME")
XDG_DEFAULTS = (".local/share", ".config", ".cache")


class CheckFailure(Exception):
    pass


class GraphicsUnavailable(CheckFailure):
    pass


# The app's own outputs, and the gallery mirror of its captures.
APP_OUTPUTS = ("work/loop-memory/looklab/", "work/gallery/looklab/")


def app_output(key, before):
    """A snapshot key inside one of the app's output folders, or a folder above one that the run created."""
    if any(key.startswith(folder) for folder in APP_OUTPUTS):
        return True
    return key.endswith("/") and key not in before and any(folder.startswith(key) for folder in APP_OUTPUTS)


def snapshot(root):
    """Include ignored files as well as tracked files; do not traverse links."""
    result = {}
    for folder, dirs, files in os.walk(root, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d != ".git")
        result[Path(folder).relative_to(root).as_posix() + "/"] = "directory"
        for name in sorted(files):
            path = Path(folder) / name
            key = path.relative_to(root).as_posix()
            if path.is_symlink():
                result[key] = ("link", os.readlink(path))
            else:
                with path.open("rb") as stream:
                    result[key] = hashlib.file_digest(stream, "sha256").hexdigest()
    return result


def scoped_env(parent=None):
    return {key: value for key, value in (os.environ if parent is None else parent).items()
            if not re.search("KEY|SECRET|TOKEN", key, re.IGNORECASE)}


def child_env(temporary):
    env = scoped_env()
    # Godot keeps its user, config, data and cache folders under AppData on Windows and under the XDG base
    # directories elsewhere. Both point inside the run's temporary folder, so the directory guard holds on Linux as
    # on Windows; Windows' environment is as it was.
    for key in ("DOTNET_CLI_HOME", "NUGET_PACKAGES", "NUGET_HTTP_CACHE_PATH",
                "NUGET_PLUGINS_CACHE_PATH", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP") + (() if os.name == "nt" else XDG_HOMES):
        folder = temporary / key.lower()
        folder.mkdir()
        env[key] = str(folder)
    for key in ("DOTNET_CLI_TELEMETRY_OPTOUT", "DOTNET_NOLOGO",
                "DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "MSBUILDDISABLENODEREUSE",
                "DOTNET_CLI_DO_NOT_USE_MSBUILD_SERVER", "PYTHONDONTWRITEBYTECODE"):
        env[key] = "1"
    # A fresh DOTNET_CLI_HOME makes every run a dotnet first run, and a first run appends
    # the .dotnet/tools folder under that home to the user's PATH for good; hundreds of runs overflowed it.
    env["DOTNET_ADD_GLOBAL_TOOLS_TO_PATH"] = "0"
    env["NUGET_FALLBACK_PACKAGES"] = ""
    env["LOOKLAB_TEMP_ROOT"] = str(temporary)
    # The Windows Python install-manager alias discovers runtimes through
    # AppData. Use the already-running interpreter after redirecting AppData.
    env["LOOKLAB_PYTHON"] = sys.executable
    return env


def inside(path, root):
    return Path(path).resolve().is_relative_to(Path(root).resolve())


class DirectoryGuard:
    def __init__(self, temporary, deadline=DIRECTORY_TIMEOUT):
        self.temporary = temporary
        self.deadline = deadline
        self.seen = set()
        self.complete = False
        self.reported = None  # seconds from process start to the end marker

    def line(self, line):
        if line.startswith("LOOKLAB_DIR "):
            try:
                _, kind, encoded = line.strip().split(" ", 2)
                path = json.loads(encoded)
            except (ValueError, json.JSONDecodeError) as exc:
                raise CheckFailure("malformed Godot directory report") from exc
            if kind not in DIRECTORIES or kind in self.seen or not isinstance(path, str):
                raise CheckFailure("invalid or repeated Godot directory: " + kind)
            if not Path(path).is_absolute() or not inside(path, self.temporary):
                raise CheckFailure(f"Godot {kind} directory is outside the temporary folder: {path}")
            self.seen.add(kind)
        elif line.strip() == "LOOKLAB_DIRS_END":
            self.complete = True
            self.finish()

    def finish(self):
        if self.seen != DIRECTORIES or not self.complete:
            raise CheckFailure("missing Godot directory report: " + ", ".join(sorted(DIRECTORIES - self.seen)) + (" (end marker)" if not self.complete else ""))


def listing(folder):
    """Observe names and mtimes only; never read personal Godot files."""
    return None if not folder.exists() else sorted((p.name, p.stat().st_mtime_ns) for p in folder.iterdir())


def real_godot_locations(parent):
    """The user's own Godot folders, which no run may touch: under AppData, and off Windows under the XDG base
    directories or their defaults in the home folder."""
    folders = [Path(parent[key]) / "Godot" for key in ("APPDATA", "LOCALAPPDATA") if parent.get(key)]
    if os.name != "nt":
        for key, default in zip(XDG_HOMES, XDG_DEFAULTS):
            if parent.get(key):
                folders.append(Path(parent[key]) / "godot")
            elif parent.get("HOME"):
                folders.append(Path(parent["HOME"]) / default / "godot")
    return folders


def verify_real_data(folders, before, project_name):
    for folder, previous in zip(folders, before):
        if (folder / "app_userdata" / project_name).exists():
            raise CheckFailure("Godot created the run's user directory in the user's own Godot folder")
        if listing(folder) != previous:
            raise CheckFailure("the user's own Godot folder listing changed: " + str(folder))


def end_tree(process, env):
    if process.poll() is None:
        if os.name == "nt":
            subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], env=scoped_env(env),
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=15, check=False)
        else:
            process.kill()
    process.wait(timeout=15)


def run_process(command, *, cwd, env, timeout, guard=None):
    """Read live output so an unsafe directory report stops the process immediately."""
    print("looklab command: " + json.dumps([str(x) for x in command]), flush=True)
    try:
        process = subprocess.Popen(command, cwd=cwd, env=scoped_env(env), stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                   text=True, errors="replace")
    except OSError as exc:
        raise CheckFailure(f"{command[0]} could not run: {exc}") from exc
    lines = queue.Queue()

    def read():
        try:
            for line in process.stdout:
                lines.put(line)
        finally:
            lines.put(None)

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    output = []
    started = time.monotonic()
    try:
        while True:
            elapsed = time.monotonic() - started
            if elapsed > timeout:
                raise CheckFailure(f"process timed out after {timeout}s")
            if guard and not guard.complete and elapsed > guard.deadline:
                raise CheckFailure(f"Godot did not complete its directory report within {guard.deadline}s")
            try:
                line = lines.get(timeout=min(0.5, timeout - elapsed))
            except queue.Empty:
                continue
            if line is None:
                break
            output.append(line)
            if guard:
                was_complete = guard.complete
                guard.line(line)
                if guard.complete and not was_complete:
                    guard.reported = time.monotonic() - started
                    process.stdin.write("LOOKLAB_DIRECTORY_GUARD_OK\n")
                    process.stdin.flush()
        process.wait(timeout=max(0.01, timeout - (time.monotonic() - started)))
        if guard:
            print(f"looklab timing: directory report after {guard.reported:.1f}s of {guard.deadline}s, exit after "
                  f"{time.monotonic() - started:.1f}s" if guard.reported is not None else "looklab timing: no directory report", flush=True)
        return subprocess.CompletedProcess(command, process.returncode, "".join(output))
    except (CheckFailure, subprocess.TimeoutExpired) as exc:
        end_tree(process, env)
        print("".join(output), end="", flush=True)
        raise CheckFailure(str(exc)) from exc
    finally:
        process.stdin.close()
        reader.join(timeout=5)
        process.stdout.close()


def exit_text(code):
    """An exit code, with the NTSTATUS form of a Windows crash (3221225501 is 0xC000001D)."""
    return f"{code} (0x{code & 0xFFFFFFFF:08X})" if code < 0 or code > 255 else str(code)


def require_success(run):
    if run.returncode:
        print(run.stdout, end="" if run.stdout.endswith("\n") else "\n")
        raise CheckFailure(f"process exited {exit_text(run.returncode)}")


def core_check(temporary, env):
    art = temporary / "art"
    project = str(LAB / "tests/LookLab.Tests.csproj")
    steps = [
        ["dotnet", "restore", project, "--configfile", str(LAB / "nuget.config"),
         "--artifacts-path", str(art), "-nodeReuse:false", "-p:UseSharedCompilation=false",
         "--disable-build-servers"],
        ["dotnet", "build", project, "--no-restore", "--artifacts-path", str(art),
         "-c", "Debug", "-nologo", "-nodeReuse:false", "-p:UseSharedCompilation=false",
         "--disable-build-servers"],
        ["dotnet", str(art / "bin/LookLab.Tests/debug/LookLab.Tests.dll"), str(ROOT)],
    ]
    for number, command in enumerate(steps, 1):
        print(f"looklab core: step {number}/3", flush=True)
        run = run_process(command, cwd=ROOT, env=env, timeout=TEST_TIMEOUT if number == 3 else BUILD_TIMEOUT)
        require_success(run)
        if number == 3:
            print(run.stdout, end="")


def find_godot(parent):
    if parent.get("LOOKLAB_GODOT"):
        path = Path(parent["LOOKLAB_GODOT"])
        if not path.is_file():
            raise CheckFailure("LOOKLAB_GODOT does not name a console executable")
        return path.resolve()
    packages = Path(parent.get("LOCALAPPDATA", "")) / "Microsoft/WinGet/Packages"
    matches = sorted(p for folder in packages.glob("GodotEngine.GodotEngine.Mono_*")
                     for p in folder.rglob(GODOT_EXE) if p.is_file())
    if len(matches) != 1:
        raise CheckFailure(f"expected exactly one {GODOT_EXE} under the WinGet Mono packages; found {len(matches)}. Set LOOKLAB_GODOT explicitly.")
    return matches[0].resolve()


def check_version(output):
    if not any(line.strip() == GODOT_VERSION or line.strip().startswith(GODOT_VERSION + ".")
               for line in output.splitlines()):
        raise CheckFailure("Godot version must be " + GODOT_VERSION + "; got " + output.strip())


def staged_sources():
    sources = []
    for name in ("app", "core"):
        source = ROOT / LAB / name
        if source.is_symlink():
            raise CheckFailure("staged sources must not contain links")
        for folder, dirs, files in os.walk(source, followlinks=False):
            dirs[:] = [d for d in dirs if d not in ("bin", "obj", ".godot")]
            for item in dirs + files:
                if (Path(folder) / item).is_symlink():
                    raise CheckFailure("staged sources must not contain links")
            for file in files:
                path = Path(folder) / file
                sources.append((path.relative_to(ROOT / LAB).as_posix(), path))
    props = ROOT / LAB / "Directory.Build.props"
    if props.is_symlink():
        raise CheckFailure("staged sources must not contain links")
    yield from sorted([*sources, ("Directory.Build.props", props)])


def source_digest():
    digest = hashlib.sha256()
    for relative, path in staged_sources():
        digest.update(f"{relative}\0{hashlib.sha256(path.read_bytes()).hexdigest()}\n".encode("utf-8"))
    return digest.hexdigest()


def stage_project(temporary, packages, project_name):
    stage = temporary / "stage"
    stage.mkdir()
    for relative, source in staged_sources():
        target = stage / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    config = '<?xml version="1.0" encoding="utf-8"?>\n<configuration>\n  <packageSources><clear /><add key="GodotLocal" value="' + escape(str(packages), {'"': '&quot;'}) + '" /></packageSources>\n  <fallbackPackageFolders><clear /></fallbackPackageFolders>\n</configuration>\n'
    (stage / "nuget.config").write_text(config, encoding="utf-8")
    project = stage / "app/project.godot"
    text = project.read_text(encoding="utf-8")
    text, count = re.subn(r'^config/name="[^"]*"$', f'config/name="{project_name}"', text, flags=re.MULTILINE)
    if count != 1 or "config/use_custom_user_dir" in text:
        raise CheckFailure("staged project needs one name and no custom user directory")
    project.write_text(text, encoding="utf-8")
    return stage


def audit_packages(cache, source):
    required = {"godot.net.sdk", "godot.sourcegenerators", "godotsharp"}
    allowed = required | {"godotsharpeditor"}
    present = set()
    for package in cache.iterdir():
        if not package.is_dir() or package.name not in allowed:
            raise CheckFailure("unexpected cached package: " + package.name)
        versions = list(package.iterdir())
        if len(versions) != 1 or versions[0].name != "4.7.2":
            raise CheckFailure("cached package is not exclusively 4.7.2: " + package.name)
        version = versions[0]
        metadata = json.loads((version / ".nupkg.metadata").read_text(encoding="utf-8"))
        if Path(metadata.get("source", "")).resolve() != source.resolve():
            raise CheckFailure("cached package came from another source: " + package.name)
        archive = version / f"{package.name}.4.7.2.nupkg"
        originals = [p for p in source.iterdir() if p.name.lower() == archive.name]
        if len(originals) != 1 or hashlib.sha256(archive.read_bytes()).digest() != hashlib.sha256(originals[0].read_bytes()).digest():
            raise CheckFailure("cached package differs from the local Godot archive: " + package.name)
        present.add(package.name)
    if not required <= present:
        raise CheckFailure("missing cached Godot packages: " + ", ".join(sorted(required - present)))


def graphics_report(output):
    lines = [line[len("LOOKLAB_GRAPHICS "):] for line in output.splitlines() if line.startswith("LOOKLAB_GRAPHICS ")]
    if len(lines) != 1:
        raise CheckFailure("missing or repeated graphics capability report")
    report = json.loads(lines[0])
    if report.get("display", "").lower() != "windows" or report.get("driver", "").lower() not in ("vulkan", "d3d12") or not report.get("adapter", "").strip():
        raise CheckFailure("graphics lane requires Windows display, Vulkan or Direct3D 12, and a non-empty adapter: " + lines[0])


def graphics_startup_unavailable(output):
    return any(message in output.lower() for message in (
        "unable to create window", "failed to create window", "cannot create vulkan device",
        "failed to create vulkan device", "unable to initialize vulkan", "failed to initialize direct3d 12",
        "cannot create vulkan instance", "can't create a vulkan device", "vkcreateinstance failed",
        "vkcreatedevice failed", "failed to create displayserver", "your gpu does not support vulkan"))


def finalizer_leftovers(output):
    """Godot's report that its C# shutdown left engine-object wrappers to the .NET finalizer.

    Godot 4.7 disposes the C# wrappers that are still alive when it shuts C# down. One that a collection has
    already found unreachable waits for the .NET finalizer thread instead; Godot names it "Leaked unsafe
    reference", and when the finalizer reaches it after C# is gone the engine stops with FATAL at
    csharp_script.cpp:1220 and exit code 0xC000001D. app/Platform/Shutdown.cs keeps every app quit clear of this
    and reports when it could not."""
    return [line for line in output.splitlines() if line.startswith(
        ("ERROR: Leaked unsafe reference", "ERROR: FATAL", "ERROR: Look Lab could not stop collections"))]


def godot_run(godot, stage, temporary, env, arguments, *, graphics=False, expected_failure=None, timeout=GODOT_TIMEOUT):
    command = [str(godot), "--path", str(stage / "app"), *arguments]
    guard = DirectoryGuard(temporary, IMPORT_DIRECTORY_TIMEOUT if "--import" in arguments else DIRECTORY_TIMEOUT)
    run = run_process(command, cwd=stage, env=env, timeout=timeout, guard=guard)
    print(run.stdout, end="")
    # The editor import quits through the editor, not the app's Shutdown; a crash there still fails by its exit code.
    leftovers = [] if "--import" in arguments else finalizer_leftovers(run.stdout)
    if leftovers:
        raise CheckFailure(f"Godot's C# shutdown left {len(leftovers)} wrapper(s) to the .NET finalizer, which can crash "
                           f"the exit (exit {exit_text(run.returncode)}): {leftovers[0]}")
    if graphics:
        # A reported dummy/headless/empty adapter is always a failure, even if
        # another line also mentions a window or driver startup error.
        if any(line.startswith("LOOKLAB_GRAPHICS ") for line in run.stdout.splitlines()):
            graphics_report(run.stdout)
        elif run.returncode and graphics_startup_unavailable(run.stdout):
            raise GraphicsUnavailable("graphics lane not run: window or real rendering driver unavailable")
        else:
            graphics_report(run.stdout)
    if expected_failure is not None:
        if run.returncode != 1 or f"LOOKLAB_FAIL {expected_failure}" not in run.stdout:
            raise CheckFailure(f"injected fault did not fail its own check: {expected_failure} "
                               f"(exit {exit_text(run.returncode)}, {len(run.stdout.splitlines())} output lines)")
    else:
        if run.returncode:
            raise CheckFailure(f"Godot exited {exit_text(run.returncode)}")
    guard.finish()
    return run


def stills_report(output):
    presets = {file.stem for file in (ROOT / LAB / "presets").glob("g1-*.json")}
    expected = {(preset, pose) for preset in presets for pose in ("rest", "mid")}
    seen, paths = set(), set()
    pattern = r"LOOKLAB_STILL preset=(g1-[a-z-]+) pose=(rest|mid) path=(work/loop-memory/looklab/captures/capture-[^ ]+\.png)"
    lines = output.splitlines()
    for line in lines:
        if not line.startswith("LOOKLAB_STILL") or line.startswith("LOOKLAB_STILLS_PASS"):
            continue
        match = re.fullmatch(pattern, line)
        if match is None:
            raise CheckFailure("stills: malformed still result")
        preset, pose, relative = match.groups()
        path = ROOT / relative
        if (preset, pose) not in expected or (preset, pose) in seen or relative in paths or not inside(path, ROOT) or not path.is_file():
            raise CheckFailure("stills: repeated, unexpected or missing capture: " + line)
        seen.add((preset, pose)); paths.add(relative)
    if len(presets) != 7 or seen != expected:
        raise CheckFailure("stills: expected every G1 preset at rest and mid-turn exactly once")
    passes = [line for line in lines if line.startswith("LOOKLAB_STILLS_PASS")]
    if passes != ["LOOKLAB_STILLS_PASS presets=7 stills=14 size=1600x1000"]:
        raise CheckFailure("stills: missing, repeated or malformed PASS result")


def godot_lane(mode, temporary, env, parent, stems=()):
    godot = find_godot(parent)
    packages = godot.parent / "GodotSharp/Tools/nupkgs"
    if not packages.is_dir():
        raise CheckFailure("Godot install has no GodotSharp/Tools/nupkgs folder")
    project_name = "LookLabCheck-" + uuid4().hex
    folders = real_godot_locations(parent)
    before = [listing(p) for p in folders]
    try:
        version = run_process([str(godot), "--version"], cwd=temporary, env=env, timeout=15)
        require_success(version)
        check_version(version.stdout)
        stage = stage_project(temporary, packages, project_name)
        project = str(stage / "app/LookLab.csproj")
        for operation in ("restore", "build"):
            command = ["dotnet", operation, project, "-nodeReuse:false", "-p:UseSharedCompilation=false", "--disable-build-servers"]
            command += ["--configfile", str(stage / "nuget.config")] if operation == "restore" else ["--no-restore", "-c", "Debug", "-nologo"]
            require_success(run_process(command, cwd=stage, env=env, timeout=BUILD_TIMEOUT))
        audit_packages(Path(env["NUGET_PACKAGES"]), packages)
        print("looklab Godot: staged build and local package audit passed", flush=True)
        godot_run(godot, stage, temporary, env, ["--headless", "--import"])
        common = ["--", str(ROOT), str(temporary)]
        if mode == "--godot":
            run = godot_run(godot, stage, temporary, env, ["--headless", *common, "stage0-cpu"])
            if "LOOKLAB_STAGE0_CPU_PASS" not in run.stdout:
                raise CheckFailure("stage 0 CPU result missing")
            run = godot_run(godot, stage, temporary, env, ["--headless", *common, "smoke"])
            if not re.search(r"^LOOKLAB_SMOKE_PASS instances=600 vertices=30480 slots=259800 parameters=42 bytes=[1-9][0-9]*$", run.stdout, re.MULTILINE):
                raise CheckFailure("app smoke result missing or counts wrong")
            for fault in ("skip-parameter", "wrong-instance-count", "changed-preset-byte"):
                godot_run(godot, stage, temporary, env, ["--headless", *common, "smoke", fault], expected_failure=fault)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll3.py"))["headless"](globals(), godot, stage, temporary, env, common)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll4.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll5.py"))["headless"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll6.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll7.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll8.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_a5.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_d03.py"))["run"](godot, stage, temporary, env, common, godot_run, CheckFailure)
        elif mode == "--godot-gpu":
            run = godot_run(godot, stage, temporary, env, [*common, "stage0-gpu"], graphics=True)
            if "LOOKLAB_STAGE0_GPU_PASS" not in run.stdout:
                raise CheckFailure("stage 0 graphics result missing")
            godot_run(godot, stage, temporary, env, [*common, "stage0-gpu", "float-offset"], graphics=True, expected_failure="float-offset")
            run = godot_run(godot, stage, temporary, env, [*common, "geometry"], graphics=True)
            if "LOOKLAB_GEOMETRY_PASS cases=10 samples=3000 framed=1 target=RGBA32F" not in run.stdout or "LOOKLAB_DRAW_COUNT_PASS instances=600 visible=600 primitives=6096000" not in run.stdout or "LOOKLAB_LAYOUT_GEOMETRY_PASS cases=6 samples=1800 target=RGBA32F" not in run.stdout:
                raise CheckFailure("shader geometry or full draw-count result missing")
            for fault in ("transpose-q", "missing-instance", "missing-view-frame", "layout-no-blend"):
                godot_run(godot, stage, temporary, env, [*common, "geometry", fault], graphics=True, expected_failure=fault)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll3.py"))["graphics"](globals(), godot, stage, temporary, env, common)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll5.py"))["graphics"](godot, stage, temporary, env, common, godot_run, CheckFailure)
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll8.py"))["graphics"](godot, stage, temporary, env, common, godot_run, CheckFailure)
        elif mode == "--stills":
            run = godot_run(godot, stage, temporary, env, [*common, "stills"], graphics=True)
            stills_report(run.stdout)
        elif mode == "--shot":
            __import__("runpy").run_path(str(ROOT / LAB / "lane_ll8.py"))["shot"](globals(), godot, stage, temporary, env, common, stems)
        else:
            godot_run(godot, stage, temporary, env, common, timeout=7200)
    finally:
        verify_real_data(folders, before, project_name)
        print("looklab Godot: real AppData unchanged", flush=True)


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    shot = bool(args) and args[0] == "--shot"
    stems = tuple(args[1:]) if shot else ()
    if (not shot and args not in ([], ["--godot"], ["--godot-gpu"], ["--run"], ["--stills"])) or (shot and
            (len(set(stems)) != len(stems) or any(re.fullmatch(r"[a-z0-9][a-z0-9-]*", s) is None or
             not (ROOT / LAB / "presets" / (s + ".json")).is_file() for s in stems))):
        print("looklab usage: check.py [--godot | --godot-gpu | --run | --stills | --shot [preset ...]]", file=sys.stderr)
        return 2
    temporary = Path(tempfile.gettempdir()) / f"looklab-check-{uuid4().hex}"
    result, before = 0, None
    try:
        temporary.mkdir()
        before = snapshot(ROOT)
        env = child_env(temporary)
        if not shot and args not in (["--run"], ["--stills"]):
            core_check(temporary, env)
        if args:
            if shot:
                godot_lane("--shot", temporary, env, os.environ, stems=stems)
            else:
                godot_lane(args[0], temporary, env, os.environ)
    except GraphicsUnavailable as exc:
        print("looklab check: " + str(exc))
        result = 3
    except (CheckFailure, OSError, ValueError) as exc:
        print("looklab check: " + str(exc))
        result = 1
    finally:
        try:
            if temporary.exists():
                shutil.rmtree(temporary)
        except OSError as exc:
            print(f"looklab check: could not remove {temporary}: {exc}")
            result = 1
        after = snapshot(ROOT) if before is not None else None
        if before is not None and (shot or args in (["--run"], ["--stills"])):
            # Interactive use and stills may write the app's own outputs.
            original = before
            before, after = ({key: value for key, value in state.items() if not app_output(key, original)}
                             for state in (before, after))
        if before is not None and after != before:
            changed = sorted(key for key in before.keys() | after.keys() if before.get(key) != after.get(key))
            print("looklab check: checkout changed: " + ", ".join(changed))
            result = 1
        elif before is not None:
            outside = " outside " + " and ".join(APP_OUTPUTS) if shot or args in (["--run"], ["--stills"]) else ""
            print(f"looklab check: checkout unchanged{outside} (including ignored files)")
    return result


if __name__ == "__main__":
    sys.exit(main())
