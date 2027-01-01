"""Build C9's product on route B offline into work/build/c9-product/<stamp>/; never launch Godot, a window or a GPU.

A product build holds eleven parts, each built from this checkout:

- `native/`: the S-A2 core (`renderer/core/build.cmd`), `sa2_interop.dll` with the shaders it loads beside it, and the
  pinned shader compiler for the solver's own stages with its licences (`copy_compiler`; a build without it runs, and
  its own view answers that stages are unavailable);
- `host/c600_shell_host.dll`: the shell's native host (`renderer/bridge/host`), a release build;
- `lx4/c600_shell_lx4.dll`: LX-4's editor library (`renderer/bridge/lx4`, C9 U8), a release build, which the shell
  loads only with `launch.py --lx4`;
- `editor/c600_shell_editor.dll`: the editor library of LP4-3's write-check-run flow (`renderer/bridge/editor`), a
  release build, which the shell's editor panel loads only with `launch.py --editor`;
- `runtime/c600-runtime.exe`: the language runtime's process (`rust/c600-runtime`, route RT1), a release build, which
  the host starts (charter E3, a draft);
- `shell/`: the Godot .NET shell (`build_shell.py`), whose samples leave out Track J's harness-only files: `record()`
  and `verify()` refuse a build that holds one (Astra D02-05);
- `assets/`: a copy of the shipped model's tracked files, which the host loads;
- `tools/node/`: the faces and the icon font that the design data names, with their licences (`copy_fonts`); the shell finds
  them there from its design folder;
- `menu/`: a copy of the twist menu that the turns' session pins (charter E2, a draft);
- `session-fixture/`: charter E3's existing session (a draft): the host's `c600-shell-session-fixture` writes a
  session of a few committed presses through the same turns, with `fixture.json`, and starts the build's runtime once to
  show that it starts. A launch reopens a fresh copy of that session.
- `session-fixture-jumble-on/`: the same with Jumble on (`--puzzle jumble-on`): the session commits `jumble.on` at its
  start and the presses commit `jumble.twist.menu`. A launch with `--puzzle jumble-on` reopens a fresh copy of it.
- in `shell/`, `project/learn/practice/`: the starts of the lessons, one for each level, which `c600-k2-lessons` makes for
  the build's own model and `build_shell.check_starts` holds to the level's digest. The maker alone knows the turns that
  they came from, and it is no part of the build.

`product.json` (`magic600-c9-product-build-v1`) names every part by its SHA-256 and gives the build identity, a digest
of those parts, which the shell's logs carry (`M600_BUILD_IDENTITY`). `launch.py` starts a product build after
`verify()` has recomputed every digest. A pass is source-build evidence only: no launch, no window, no GPU.

  python -B renderer/shell/build_product.py [--godot <exe>]
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import datetime as dt
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHELL = ROOT / "renderer" / "shell"
BUILD_ROOT = ROOT / "work" / "build" / "c9-product"
FORMAT = "magic600-c9-product-build-v1"
RECORD = "product.json"
KERNEL_LIST = "kernel.json"
KERNEL_FORMAT = "magic600-kernel-files"
KERNEL_PART = "kernel:kernel.json"
KERNEL_PARTS = ("engine", "host libraries", "language runtime", "model files", "twist menu")
PRODUCT_BUILD_ENV = "M600_PRODUCT_BUILD"
CORE_DLL = "native/sa2_interop.dll"
HOST_DLL = "host/c600_shell_host.dll"
LX4_DLL = "lx4/c600_shell_lx4.dll"
EDITOR_DLL = "editor/c600_shell_editor.dll"
PROJECT = "shell/project"
LEARN = PROJECT + "/learn"
ASSETS = "assets"
# The twist menu that the turns' session pins (charter E2; draft: the I_a menu that KN3's and c600-input's tests pin;
# G6 owns the menu).
MENU_SOURCE = "research/jumbling/fixtures/wj-I_a.json"
MENU = "menu/wj-I_a.json"
RUNTIME = "runtime/c600-runtime.exe"
# The shader compiler for the solver's own stages (K2 step 5, RPI.71): the `dxc` that tools/toolchain.lock.json pins. The
# core loads these two files from its own folder and from nowhere else. Another folder that holds the unpacked release
# may be named in M600_DXC; the digests decide.
COMPILER_FOLDER = "tools/.dxc/v1.9.2609"
COMPILER_ENV = "M600_DXC"
COMPILER = {"dxcompiler.dll": "0689e2fee0a1c9df8662a59680469f24e2a3ad7ce6bbbcc9284f7a83172bfc59",
            "dxil.dll": "64be2368211d257a038a7d4ea6bb3e24c878eb8d588c7b8414fccf759b69c2ac"}
COMPILER_LICENCES = ("LICENCE-MIT.txt", "LICENSE-LLVM.txt", "LICENSE-MS.txt")
# The faces and the icon font that the design data names, from the packages that tools/toolchain.lock.json pins. The shell looks
# for `tools/node` in the folders above its design data, and so finds the build's own.
FONTS = "tools/node"
FONT_DATA = ("tools/looklab/data/design/system.json", "tools/looklab/data/design/icons.json")
FONT_LICENCES = ("LICENSE", "LICENSE.txt")
REQUIRED_KERNEL_FILES = (
    ("engine", CORE_DLL),
    ("host libraries", HOST_DLL),
    ("host libraries", LX4_DLL),
    ("host libraries", EDITOR_DLL),
    ("language runtime", RUNTIME),
    ("model files", "assets/manifest.json"),
    ("twist menu", MENU),
)
# Each puzzle's session fixture folder and the prefix of its part names (the shell's puzzle names, EventLog.Puzzles).
FIXTURES = {"jumble-off": "session-fixture", "jumble-on": "session-fixture-jumble-on"}
FIXTURE_PARTS = {"jumble-off": "fixture:", "jumble-on": "fixture-jumble-on:"}
FIXTURE = FIXTURES["jumble-off"]
FIXTURE_RECORD = FIXTURE + "/fixture.json"
FIXTURE_SESSION = FIXTURE + "/session"


def fixture_record(puzzle: str) -> str:
    """The build-relative path of `puzzle`'s fixture record."""
    return FIXTURES[puzzle] + "/fixture.json"


def fixture_session(puzzle: str) -> str:
    """The build-relative path of `puzzle`'s fixture session."""
    return FIXTURES[puzzle] + "/session"

BRIDGE = ROOT / "renderer" / "bridge"
FIXTURE_TARGET = BRIDGE / "target" / "fixture-builder"
RUST = ROOT / "rust"
sys.path.insert(0, str(SHELL))
sys.path.insert(0, str(ROOT / "renderer" / "acceptance"))
import build_shell  # noqa: E402
import prepare_host  # noqa: E402  (the harness's Godot locator, logged runs and digests)


class ProductError(Exception):
    """A product build that is missing, malformed or changed since it was built."""


def core_command(native: Path) -> list[str]:
    return ["cmd.exe", "/d", "/c", "call", str(ROOT / "renderer" / "core" / "build.cmd"), str(native)]


def host_command() -> list[str]:
    return ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path", str(BRIDGE / "Cargo.toml"),
            "--lib", "-p", "c600-shell-host"]


def host_env(env: dict[str, str] | None = None) -> dict[str, str]:
    """Environment for building the product host library with compile-time product mode enabled."""
    return {**(env or {}), PRODUCT_BUILD_ENV: "1"}


def fixture_build_command() -> list[str]:
    """Build the session-fixture writer and the maker of the lessons' starts as a development build in its own target
    folder (not part of the product)."""
    return ["cargo", "build", "--locked", "--offline", "--release", "--target-dir", str(FIXTURE_TARGET),
            "--manifest-path", str(BRIDGE / "Cargo.toml"), "-p", "c600-shell-host",
            "--bin", "c600-shell-session-fixture", "--bin", "c600-k2-lessons"]


def fixture_writer() -> Path:
    """Where `fixture_build_command` leaves the writer; build_d02_fixtures.py runs it from here too."""
    return FIXTURE_TARGET / "release" / "c600-shell-session-fixture.exe"


def fixture_env(env: dict[str, str] | None = None) -> dict[str, str]:
    """Environment for building and running the fixture writer without product mode enabled."""
    return {k: v for k, v in (env or {}).items() if k != PRODUCT_BUILD_ENV}


def lx4_command() -> list[str]:
    return ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path", str(BRIDGE / "Cargo.toml"),
            "-p", "c600-shell-lx4"]


def editor_command() -> list[str]:
    return ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path", str(BRIDGE / "Cargo.toml"),
            "-p", "c600-shell-editor"]


def runtime_command() -> list[str]:
    return ["cargo", "build", "--locked", "--offline", "--release", "--manifest-path", str(RUST / "Cargo.toml"),
            "-p", "c600-runtime"]


def fixture_command(build: Path, puzzle: str = "jumble-off") -> list[str]:
    """The host's fixture writer of `puzzle` over the build's own model, menu and runtime."""
    return [str(fixture_writer()), "--assets", str(build / ASSETS),
            "--menu", str(build / MENU), "--out", str(build / FIXTURES[puzzle]), "--puzzle", puzzle,
            "--runtime", str(build / RUNTIME)]


def lessons_command(build: Path) -> list[str]:
    """The maker of the lessons' starts over the build's own model and menu, into the staged learn/
    (build_shell.check_starts)."""
    return [str(FIXTURE_TARGET / "release" / "c600-k2-lessons.exe"), "--assets", str(build / ASSETS),
            "--menu", str(build / MENU), "--out", str(build / LEARN / build_shell.STARTS)]


def part_paths(build: Path) -> dict[str, Path]:
    """Every file the product loads, by part name: the core with its shaders, the host, LX-4's library, the editor
    library, the runtime, the shell's assembly and project files with the lessons' starts (not Godot's or dotnet's
    generated folders), the model's files, the twist menu and each puzzle's session fixture."""
    native, project, assets = build / "native", build / PROJECT, build / ASSETS
    paths = {"core:sa2_interop.dll": build / CORE_DLL, "host:c600_shell_host.dll": build / HOST_DLL,
             "lx4:" + Path(LX4_DLL).name: build / LX4_DLL, "editor:" + Path(EDITOR_DLL).name: build / EDITOR_DLL,
             "runtime:" + Path(RUNTIME).name: build / RUNTIME, "shell:assembly": project / build_shell.ASSEMBLY,
             "menu:" + Path(MENU).name: build / MENU, KERNEL_PART: build / KERNEL_LIST}
    for puzzle, prefix in FIXTURE_PARTS.items():
        paths[prefix + "fixture.json"] = build / fixture_record(puzzle)
    if native.is_dir():
        paths.update({"core:" + p.name: p for p in native.iterdir() if p.is_file() and p.suffix.lower() == ".dxil"})
        paths.update({"compiler:" + name: native / name for name in COMPILER if (native / name).is_file()})
    if project.is_dir():
        paths.update({"shell:" + p.relative_to(project).as_posix(): p for p in project.rglob("*")
                      if p.is_file() and not any(part in prepare_host.EXCLUDED
                                                 for part in p.relative_to(project).parts[:-1])})
    if (build / FONTS).is_dir():
        paths.update({"fonts:" + p.relative_to(build / FONTS).as_posix(): p for p in (build / FONTS).rglob("*") if p.is_file()})
    if assets.is_dir():
        paths.update({"assets:" + p.relative_to(assets).as_posix(): p for p in assets.rglob("*") if p.is_file()})
    for puzzle, prefix in FIXTURE_PARTS.items():
        fixture = build / FIXTURES[puzzle]
        if fixture.is_dir():
            paths.update({prefix + p.relative_to(fixture).as_posix(): p for p in fixture.rglob("*") if p.is_file()})
    return paths


def copy_assets(target: Path) -> int:
    """Copy the shipped model's tracked files (assets/ in this checkout) into `target`; the count copied."""
    names = [name for name in prepare_host.git("ls-files", "-z", "--", "assets").split("\0") if name]
    if "assets/manifest.json" not in names:
        raise ProductError("this checkout tracks no assets/manifest.json")
    for name in names:
        destination = target / Path(name).relative_to("assets")
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, destination)
    return len(names)


def copy_menu(target: Path) -> None:
    """Copy the tracked twist menu record (MENU_SOURCE) to `target`."""
    if prepare_host.git("ls-files", "--", MENU_SOURCE).strip() != MENU_SOURCE:
        raise ProductError(f"this checkout tracks no {MENU_SOURCE}")
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / MENU_SOURCE, target)


def copy_compiler(native: Path) -> bool:
    """Puts the pinned shader compiler and its licences beside the core; False when this machine does not have it.
    Files that are not the pinned ones end the build."""
    folder = Path(os.environ.get(COMPILER_ENV) or ROOT / COMPILER_FOLDER)
    sources = {name: folder / "bin" / "x64" / name for name in COMPILER}
    if not any(path.is_file() for path in sources.values()):
        return False
    for name, path in sources.items():
        if not path.is_file() or prepare_host.sha256(path) != COMPILER[name]:
            raise ProductError(f"{name} in {folder} is not the pinned shader compiler")
        shutil.copy2(path, native / name)
    for name in COMPILER_LICENCES:
        shutil.copy2(folder / name, native / ("dxc-" + name))
    return True


def font_files() -> list[str]:
    """What the design data names of the font packages: paths below tools/node."""
    def named(value) -> list[str]:
        if isinstance(value, str):
            return [value] if "/node_modules/" in value else []
        return [name for item in (value.values() if isinstance(value, dict) else value if isinstance(value, list) else ())
                for name in named(item)]
    return sorted({name for data in FONT_DATA for name in named(json.loads((ROOT / data).read_text(encoding="utf-8")))})


def copy_fonts(target: Path, roots: list[Path] | None = None) -> int:
    """Puts the faces and the icon font that the design names, with their licences, where the shell finds them; the count of files.
    A build without them would show letters in place of its icons, so a missing one ends the build."""
    if roots is None:
        # A linked worktree has no packages of its own: those of the main checkout are meant, as the shell takes them too.
        common = (ROOT / prepare_host.git("rev-parse", "--git-common-dir").strip()).resolve()
        roots = [ROOT / FONTS, common.parent / FONTS]
    files = font_files()
    if not files:
        raise ProductError("the design data names no font files")
    copied = set()
    for name in files:
        package, inner = name.split("/node_modules/", 1)
        parts = inner.split("/")
        folder = f"{package}/node_modules/" + "/".join(parts[:2 if parts[0].startswith("@") else 1])
        root = next((root for root in roots if (root / name).is_file()), None)
        if root is None:
            raise ProductError(f"the font file {name} is not installed: python tools/toolchain/bootstrap.py install {package}")
        licences = [f"{folder}/{licence}" for licence in FONT_LICENCES if (root / folder / licence).is_file()]
        if not licences:
            raise ProductError(f"the font package {package} has no licence beside it")
        for wanted in [name, *licences]:
            (target / wanted).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(root / wanted, target / wanted)
            copied.add(wanted)
    return len(copied)


def kernel_part(name: str) -> str | None:
    """The kernel-zone part that `part_paths` entry `name` belongs to, or None outside the kernel zone. The checkers
    and the policy table are compiled into the host libraries and the language runtime."""
    if name.startswith(("core:", "compiler:")):
        return "engine"
    if name.startswith(("host:", "lx4:", "editor:")):
        return "host libraries"
    if name.startswith("runtime:"):
        return "language runtime"
    if name.startswith("assets:"):
        return "model files"
    if name.startswith("menu:"):
        return "twist menu"
    return None


def kernel_list(build: Path) -> dict:
    """One list of the kernel zone's files (`kernel.json`) with each file's SHA-256; `assets/manifest.json` is only
    read. Covered by `product.json`'s build identity as `kernel:kernel.json`."""
    files = []
    seen = set()
    present = set()
    has_shader = False
    for name, path in sorted(part_paths(build).items()):
        part = kernel_part(name)
        if part is None:
            continue
        if not path.is_file():
            raise ProductError(f"kernel part {name} is missing")
        rel = path.relative_to(build).as_posix()
        files.append({"part": part, "path": rel, "sha256": prepare_host.sha256(path)})
        seen.add(part)
        present.add((part, rel))
        if part == "engine" and rel.startswith("native/") and rel.lower().endswith(".dxil"):
            has_shader = True
    missing_parts = [part for part in KERNEL_PARTS if part not in seen]
    missing_files = [item for item in REQUIRED_KERNEL_FILES if item not in present]
    if missing_parts or missing_files or not has_shader:
        raise ProductError(
            f"the kernel digest list is not whole (missing parts: {missing_parts}, "
            f"missing files: {missing_files}, shader: {has_shader})"
        )
    return {"format": KERNEL_FORMAT, "version": 1, "files": files}


def identity(digests: dict[str, str]) -> str:
    """The build identity: a digest of every part's name and SHA-256, in name order."""
    canonical = json.dumps(dict(sorted(digests.items())), separators=(",", ":"), sort_keys=True)
    return "c9-product-" + hashlib.sha256(canonical.encode("utf-8")).hexdigest()[:16]


def refuse_harness_only(paths: list[str]) -> None:
    """ProductError when a build-relative path names one of Track J's harness-only files (build_shell.HARNESS_ONLY):
    its defect lists and sessions are never product data (Astra D02-05)."""
    found = sorted(path for path in paths if build_shell.harness_only(Path(path).name))
    if found:
        raise ProductError(f"the build holds Track J's harness-only files, which are never product data: {found}")


def record(build: Path, executable: Path, head: str, dirty: bool) -> dict:
    refuse_harness_only([path.relative_to(build).as_posix() for path in part_paths(build).values()])
    parts = {name: {"path": path.relative_to(build).as_posix(), "sha256": prepare_host.sha256(path)}
             for name, path in sorted(part_paths(build).items())}
    shaders = [name for name in parts if name.startswith("core:") and name.endswith(".dxil")]
    if not shaders:
        raise ProductError("the core build has no shaders beside its DLL")
    for puzzle, prefix in FIXTURE_PARTS.items():
        if not any(name.startswith(prefix + "session/") for name in parts):
            raise ProductError(f"the {puzzle} session fixture holds no session")
    return {
        "format": FORMAT,
        "evidence": "source build only: never launched",
        "identity": identity({name: part["sha256"] for name, part in parts.items()}),
        "head": head,
        "dirty": dirty,
        "godot": {"executable": str(executable), "sha256": prepare_host.sha256(executable),
                  "version_expected": prepare_host.GODOT_VERSION},
        "parts": parts,
        "commands": {"core": "renderer/core/build.cmd <build>/native",
                     "host": ("M600_PRODUCT_BUILD=1 cargo build --locked --offline --release --manifest-path "
                              "renderer/bridge/Cargo.toml --lib -p c600-shell-host"),
                     "fixture_builder": ("cargo build --locked --offline --release --target-dir "
                                         "renderer/bridge/target/fixture-builder --manifest-path "
                                         "renderer/bridge/Cargo.toml -p c600-shell-host "
                                         "--bin c600-shell-session-fixture --bin c600-k2-lessons"),
                     "lessons": ("c600-k2-lessons --assets <build>/assets --menu <build>/menu/wj-I_a.json "
                                 f"--out <build>/{LEARN}/{build_shell.STARTS}"),
                     "lx4": ("cargo build --locked --offline --release --manifest-path renderer/bridge/Cargo.toml "
                             "-p c600-shell-lx4"),
                     "editor": ("cargo build --locked --offline --release --manifest-path renderer/bridge/Cargo.toml "
                                "-p c600-shell-editor"),
                     "runtime": "cargo build --locked --offline --release --manifest-path rust/Cargo.toml -p c600-runtime",
                     "shell": " ".join(build_shell.build_command()),
                     **{"fixture " + puzzle: ("c600-shell-session-fixture --assets <build>/assets --menu "
                                              f"<build>/menu/wj-I_a.json --out <build>/{folder} --puzzle {puzzle} "
                                              "--runtime <build>/runtime/c600-runtime.exe")
                        for puzzle, folder in FIXTURES.items()}},
    }


def verify(build: Path) -> dict:
    """product.json of `build` after recomputing every part's SHA-256 and the identity; ProductError otherwise."""
    try:
        product = json.loads((build / RECORD).read_text(encoding="utf-8"))
    except (OSError, ValueError, UnicodeError) as error:
        raise ProductError(f"{RECORD} unreadable: {error}") from None
    if not isinstance(product, dict) or product.get("format") != FORMAT or not isinstance(product.get("parts"), dict):
        raise ProductError(f"{RECORD} is not {FORMAT}")
    refuse_harness_only([str(part.get("path", "")) for part in product["parts"].values() if isinstance(part, dict)]
                        + [path.relative_to(build).as_posix() for path in part_paths(build).values()])
    expected = {name: build / part["path"] for name, part in product["parts"].items()}
    if set(expected) != set(part_paths(build)):
        raise ProductError("the build's files differ from the parts product.json names")
    for name, path in expected.items():
        if not path.is_file() or prepare_host.sha256(path) != product["parts"][name]["sha256"]:
            raise ProductError(f"part {name} changed or is missing")
    if identity({name: part["sha256"] for name, part in product["parts"].items()}) != product.get("identity"):
        raise ProductError("the identity does not match the parts")
    try:
        listed = json.loads((build / KERNEL_LIST).read_text(encoding="utf-8"))
    except (OSError, ValueError, UnicodeError) as error:
        raise ProductError(f"{KERNEL_LIST} unreadable: {error}") from None
    if listed != kernel_list(build):
        raise ProductError(f"{KERNEL_LIST} does not match the kernel zone files")
    godot = product.get("godot") or {}
    executable = Path(str(godot.get("executable", "")))
    if executable.name != prepare_host.GODOT_EXE or not executable.is_file() \
            or prepare_host.sha256(executable) != godot.get("sha256"):
        raise ProductError("the Godot executable changed or is missing")
    return product


def newest(root: Path = BUILD_ROOT) -> Path | None:
    """The newest product build that holds product.json, or None."""
    found = sorted((path.parent for path in root.glob(f"*/{RECORD}")), key=lambda path: path.name)
    return found[-1] if found else None


def build(godot: str | None) -> Path:
    executable, _ = prepare_host.locate_without_launch(godot)
    head = prepare_host.git("rev-parse", "HEAD").strip()
    dirty = prepare_host.git("status", "--porcelain", "--", "renderer", "rust", "assets").strip() != ""
    out = BUILD_ROOT / dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    native, host, lx4, runtime, logs = out / "native", out / "host", out / "lx4", out / "runtime", out / "logs"
    editor = out / "editor"
    if len(str(native)) > prepare_host.BUILD_PATH_LIMIT:
        raise ProductError("checkout path too long for the native build; use a shorter checkout path")
    if any(c in str(native) for c in ('"', "\r", "\n")):
        raise ProductError("unsupported build path")
    # Plain mkdir under the ignored work tree, never %TEMP% (Application Control).
    out.mkdir(parents=True)
    for folder in (native, host, lx4, editor, runtime, logs):
        folder.mkdir()
    env = os.environ.copy()
    for name in ("M600_SA2_CPU_CHECK", prepare_host.INJECT, PRODUCT_BUILD_ENV):
        env.pop(name, None)
    # First, since a missing package ends the build.
    print(f"fonts: {copy_fonts(out / FONTS)} files", flush=True)
    print(f"core: {native}", flush=True)
    prepare_host.run_logged(core_command(native), ROOT, env, 1200, logs / "core")
    print("compiler: " + ("the pinned dxc" if copy_compiler(native) else
                          "none here, so the solver's own stages answer that they are unavailable"), flush=True)
    print("host: cargo build --release --lib -p c600-shell-host (M600_PRODUCT_BUILD=1)", flush=True)
    # From renderer/bridge, so that cargo reads its .cargo/config.toml: the vendored crates, with no network.
    prepare_host.run_logged(host_command(), BRIDGE, host_env(env), 1800, logs / "host")
    shutil.copy2(BRIDGE / "target" / "release" / "c600_shell_host.dll", host / "c600_shell_host.dll")
    print("lx4: cargo build --release -p c600-shell-lx4", flush=True)
    prepare_host.run_logged(lx4_command(), BRIDGE, env, 1800, logs / "lx4")
    shutil.copy2(BRIDGE / "target" / "release" / "c600_shell_lx4.dll", out / LX4_DLL)
    print("editor: cargo build --release -p c600-shell-editor", flush=True)
    prepare_host.run_logged(editor_command(), BRIDGE, env, 1800, logs / "editor")
    shutil.copy2(BRIDGE / "target" / "release" / "c600_shell_editor.dll", out / EDITOR_DLL)
    print("runtime: cargo build --release -p c600-runtime", flush=True)
    # From rust/, so that cargo reads its .cargo/config.toml.
    prepare_host.run_logged(runtime_command(), RUST, env, 1800, logs / "runtime")
    shutil.copy2(RUST / "target" / "release" / "c600-runtime.exe", out / RUNTIME)
    build_shell.build(str(executable), out / "shell")
    print(f"assets: {copy_assets(out / ASSETS)} files", flush=True)
    copy_menu(out / MENU)
    print("fixture-builder: cargo build --release --bin c600-shell-session-fixture --bin c600-k2-lessons "
          "(development build)", flush=True)
    prepare_host.run_logged(fixture_build_command(), BRIDGE, fixture_env(env), 1800, logs / "fixture-builder")
    prepare_host.run_logged(lessons_command(out), ROOT, fixture_env(env), 600, logs / "lessons")
    print(f"lessons: {build_shell.check_starts(out / LEARN)} starts", flush=True)
    for puzzle in FIXTURES:
        print(f"fixture: c600-shell-session-fixture --puzzle {puzzle} (starts the runtime once)", flush=True)
        prepare_host.run_logged(fixture_command(out, puzzle), ROOT, fixture_env(env), 600,
                                logs / ("fixture" if puzzle == "jumble-off" else "fixture-" + puzzle))
    prepare_host.write_new(out / KERNEL_LIST, kernel_list(out))
    prepare_host.write_new(out / RECORD, record(out, Path(executable).resolve(), head, dirty))
    verify(out)
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--godot", help="the pinned Godot 4.7.2 .NET executable, if not the winget install")
    args = parser.parse_args(argv)
    try:
        out = build(args.godot)
        product = verify(out)
    except (OSError, RuntimeError, ProductError, subprocess.SubprocessError) as error:
        print(f"FAIL: {error}")
        return 1
    print(f"PASS: product build {product['identity']} in {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
