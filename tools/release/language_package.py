"""Inventory, build and check the LP6 language product using the local checkout."""

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath, PureWindowsPath
import re
import subprocess
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[2]
INVENTORY = "tools/release/language-inventory.json"
LOCK = "rust/Cargo.lock"
MODEL_MANIFEST = "assets/manifest.json"
THEORY_BOOK = "research/theory"
STAGE_RECORDS = "research/jumbling/restoration"

TOOL_MEMBERS = {
    "c600-k2-judge": "Judges the solver agent's runs; it is no part of the program.",
    "c600-lx2": "Runs LX-2's runtime measurements and fault-injection trials.",
    "c600-lx4": "Generates LX-4's benchmark modules and edit script.",
}
TOOL_BINARIES = {
    "c600-jumble-adapter": "Serves the jumbling differential oracle.",
    "c600-jumble-route": "Serves the command-layer jumbling differential oracle.",
    "c600-jumble-contacts": "Computes domain contact graphs for the Look Lab jumble samples (ADR-D02 B15).",
    "c600-lp3-oracle": "Replays the LP3 oracle cases through the command layer.",
    "c600-lp3-source": "Replays the LP3 oracle cases through the built-in script.",
    "c600-oracle-adapter": "Serves the full-model differential oracle.",
    "c600-runtime-hooked": "Records calls to the runtime's LX-2 fault hook.",
    "c600-stage-hlsl": "Generates shaders for the renderer build outside LP6.",
}

# RTE.70's pinned numeric dependency set (rust/c600-run/tests/tables.rs).
APPROVED_EXTERNAL = {"autocfg": "1.5.1", "num-bigint": "0.5.1", "num-integer": "0.1.47", "num-traits": "0.2.19"}
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"

RUST_STRING = r'r(?P<hashes>#*)"(?P<raw>.*?)"(?P=hashes)|(?P<quoted>"(?:\\.|[^"\\])*")'
RUST_CHAR = r"'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'"
COMMENTS_AND_LITERALS = re.compile(r"(?P<comment>//[^\n]*|/\*)|" + RUST_STRING + "|" + RUST_CHAR, re.S)
BLOCK_DELIMITER = re.compile(r"/\*|\*/")
INCLUDES_AND_LITERALS = re.compile(r"(?P<include>\binclude_(?:str|bytes)\s*!)|" + RUST_STRING + "|" + RUST_CHAR, re.S)
INCLUDE_ARGUMENT = re.compile(r"\s*(?P<open>[({\[])\s*(?:" + RUST_STRING + r")\s*,?\s*(?P<close>[)}\]])", re.S)


class PackageError(ValueError):
    pass


def canonical(data):
    return (json.dumps(data, sort_keys=True, separators=(",", ":")) + "\n").encode("utf-8")


def read_toml(path):
    with path.open("rb") as stream:
        return tomllib.load(stream)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def shipped_path(name):
    path = PurePosixPath(name.casefold())
    if path.is_absolute() or not path.parts or ".." in path.parts or PurePosixPath(name).as_posix() != name:
        raise PackageError(f"expected a canonical relative path: {name}")
    if "\\" in name or ":" in name:
        raise PackageError(f"expected a canonical relative path: {name}")
    for folder in (THEORY_BOOK, STAGE_RECORDS, "research"):
        if path.is_relative_to(folder):
            raise PackageError(f"excluded package path: {name} (under {folder}/)")
    if path.suffix in {".lean", ".olean", ".proof"} or "proofs" in path.parts:
        raise PackageError(f"excluded proof file: {name}")
    return name


def relative_path(root, path):
    try:
        return path.resolve().relative_to(root).as_posix()
    except ValueError as exc:
        raise PackageError(f"path is outside {root.name}: {path}") from exc


def binary_targets(crate, manifest):
    package = manifest["package"]
    candidates = {package["name"]: crate / "src/main.rs"}
    candidates.update((path.stem, path) for path in (crate / "src/bin").glob("*.rs"))
    candidates.update((path.parent.name, path) for path in (crate / "src/bin").glob("*/main.rs"))
    explicit = {entry["name"]: crate / entry["path"] if "path" in entry else candidates[entry["name"]]
                for entry in manifest.get("bin", [])}
    if not package.get("autobins", True):
        return explicit
    named_sources = set(explicit.values())
    return {name: path for name, path in candidates.items() if path.is_file() and path not in named_sources} | explicit


def member_files(crate):
    paths = []
    for folder, directories, files in crate.walk():
        if "target" in directories:
            directories.remove("target")
        paths.extend(folder / name for name in files)
    return sorted(paths, key=lambda path: path.relative_to(crate).as_posix())


def source_digest(crate, paths):
    digest = hashlib.sha256()
    for path in paths:
        # Length framing makes the sorted path/byte pairs unambiguous.
        name = path.relative_to(crate).as_posix().encode("utf-8")
        contents = path.read_bytes()
        for field in (name, contents):
            digest.update(len(field).to_bytes(8, "big"))
            digest.update(field)
    return digest.hexdigest()


def rust_code(source):
    """Remove Rust comments while preserving string and character literals."""
    parts = []
    cursor = 0
    start = 0
    while match := COMMENTS_AND_LITERALS.search(source, cursor):
        cursor = match.end()
        if match["comment"] is None:
            continue
        if match["comment"] == "/*":
            depth = 1
            for delimiter in BLOCK_DELIMITER.finditer(source, cursor):
                depth += 1 if delimiter[0] == "/*" else -1
                if depth == 0:
                    cursor = delimiter.end()
                    break
            else:
                raise PackageError("unterminated Rust block comment")
        parts.extend((source[start:match.start()], " "))
        start = cursor
    parts.append(source[start:])
    return "".join(parts)


def includes(root, path):
    source = path.read_text(encoding="utf-8")
    if "include_str" not in source and "include_bytes" not in source:
        return
    source = rust_code(source)
    for match in INCLUDES_AND_LITERALS.finditer(source):
        if match["include"] is None:
            continue
        argument = INCLUDE_ARGUMENT.match(source, match.end())
        if argument is None or "({[".index(argument["open"]) != ")}]".index(argument["close"]):
            raise PackageError(f"cannot resolve a non-literal include in {relative_path(root, path)}")
        name = argument["raw"] if argument["quoted"] is None else json.loads(argument["quoted"])
        windows_path = PureWindowsPath(name)
        if windows_path.drive or windows_path.root or PurePosixPath(name).is_absolute():
            raise PackageError(f"absolute include path in {relative_path(root, path)}: {name}")
        yield shipped_path(relative_path(root, path.parent / name))


def required_match(pattern, source, context):
    match = re.search(pattern, source, re.S)
    if match is None:
        raise PackageError(f"cannot derive {context} from the Rust source")
    return match


def archive_checkers(root):
    archive = root / "rust/c600-checkers/src/archive"
    registry = rust_code((archive / "mod.rs").read_text(encoding="utf-8"))
    stages = re.findall(r"\b(s\d+)::SUBCHECKERS\b", registry)
    entries = {}
    for stage in stages:
        registry = rust_code((archive / stage / "mod.rs").read_text(encoding="utf-8"))
        registered = required_match(r"static\s+SUBCHECKERS\s*:[^=]+?=\s*&\[(.*?)\]\s*;", registry, stage)[1]
        for reference in filter(str.strip, registered.split(",")):
            module, symbol = reference.strip().removeprefix("&").split("::")
            path = archive / stage / (module + ".rs")
            source = rust_code(path.read_text(encoding="utf-8"))
            sources = required_match(rf"static\s+{re.escape(symbol)}\s*:\s*SubChecker\s*=.*?sources:\s*&(\w+)",
                                     source, reference)[1]
            identifier = required_match(rf'static\s+{sources}\s*:\s*Sources\s*=\s*Sources::new\(\s*"([^"]+)"',
                                        source, reference)[1]
            if not identifier.startswith(stage + ".") or identifier in entries:
                raise PackageError(f"invalid or duplicate archive checker ID: {identifier}")
            entries[identifier] = shipped_path(relative_path(root, path))
    if not entries:
        raise PackageError("no research-archive checkers are registered")
    return [{"id": identifier, "path": path} for identifier, path in sorted(entries.items())]


def editions(root):
    record = root / "rust/c600-session/src/persist/record.rs"
    source = rust_code(record.read_text(encoding="utf-8"))
    formats = required_match(r'fn ident\(.*?format!\("([^"]+)"\).*?format!\("([^"]+)"\)',
                             source, "record format names")
    version = int(required_match(r'header\.get\("version"\)\s*==\s*Some\(&Json::Int\((\d+)\)\)',
                                 source, "record version")[1])
    # c600-import writes the archive (package::write) and reads it back, so the product writes this edition too (LP6-21).
    entries = [{"format": "C600-MIGRATE", "version": 1, "access": ["read", "write"]}]
    for kind_array, template in zip(("FROZEN_KINDS", "DRAFT_KINDS"), formats.groups()):
        match = required_match(rf'const {kind_array}:\s*\[&str;\s*(\d+)\]\s*=\s*\[(.*?)\];', source, kind_array)
        kinds = re.findall(r'"([\w-]+)"', match[2])
        if len(kinds) != int(match[1]) or "{kind}" not in template:
            raise PackageError(f"cannot derive every edition in {kind_array}")
        entries.extend({"format": template.format(kind=kind), "version": version, "access": ["read", "write"]}
                       for kind in kinds)
    return sorted(entries, key=lambda entry: (entry["format"], entry["version"]))


def runtime_files(root):
    manifest_path = root / MODEL_MANIFEST
    shipped_path(relative_path(root, manifest_path))
    contents = manifest_path.read_bytes()
    manifest = json.loads(contents)
    files = [{"path": MODEL_MANIFEST, "sha256": hashlib.sha256(contents).hexdigest()}]
    for name, digest in sorted(manifest["files"].items()):
        if PurePosixPath(shipped_path(name)).parent != PurePosixPath("assets"):
            raise PackageError(f"invalid model manifest path: {name}")
        shipped_path(relative_path(root, root / name))
        if sha256(root / name) != digest:
            raise PackageError(f"model manifest digest differs for {name}")
        files.append({"path": name, "sha256": digest})
    return files


def derive_inventory(root):
    rust = root / "rust"
    members = {}
    compiled = set()
    research = set()
    for directory in sorted(read_toml(rust / "Cargo.toml")["workspace"]["members"]):
        crate = rust / directory
        manifest = read_toml(crate / "Cargo.toml")
        package = manifest["package"]
        name = package["name"]
        tool = TOOL_MEMBERS.get(name)
        paths = member_files(crate)
        library = crate / manifest.get("lib", {}).get("path", "src/lib.rs")
        library_path = relative_path(root, library) if library.is_file() else None
        crate_path = relative_path(root, crate)
        if not tool:
            shipped_path(crate_path)
            if library_path is not None:
                shipped_path(library_path)
        binaries = {}
        tooling_sources = set()
        product_sources = {library}
        build_script = package.get("build", "build.rs")
        if isinstance(build_script, str):
            product_sources.add(crate / build_script)
        for binary, source in binary_targets(crate, manifest).items():
            reason = tool or TOOL_BINARIES.get(binary)
            source_path = relative_path(root, source)
            if reason:
                tooling_sources.add(source)
            else:
                product_sources.add(source)
                shipped_path(source_path)
            binaries[binary] = {"path": source_path, "role": "tool" if reason else "product",
                                "reason": reason or f"Runs {name}'s product functionality."}
        members[name] = {"path": crate_path, "role": "tool" if tool else "product",
                         "reason": tool or " ".join(package.get("description", "Language product crate.").split()),
                         "binaries": binaries, "library": library_path}
        if tool:
            continue
        for source in paths:
            if source.suffix != ".rs" or source in tooling_sources:
                continue
            if source not in product_sources and not source.is_relative_to(crate / "src"):
                continue
            for path in includes(root, source):
                if not (root / path).is_file():
                    raise PackageError(f"missing compiled-in file: {path}")
                tag = "research-library" if name == "c600-library" and Path(path).match("research_*.6cs") else name
                compiled.add((path, tag))
        if name == "c600-library":
            research = {relative_path(root, path) for path in paths
                        if path.is_relative_to(crate / "src") and path.match("research_*.6cs")}
    if not research or research != {path for path, tag in compiled if tag == "research-library"}:
        raise PackageError("the product must compile in all research library modules")
    if members.get("c600-checkers", {}).get("role") != "product":
        raise PackageError("the research-archive checker crate must be a product member")
    external = [{"name": entry["name"], "version": entry["version"], "source": entry.get("source"),
                 "checksum": entry.get("checksum")}
                for entry in read_toml(root / LOCK)["package"] if "source" in entry or entry["name"] not in members]
    return {
        "schema_version": 1,
        "members": members,
        "compiled_files": [{"path": path, "tag": tag} for path, tag in sorted(compiled)],
        "runtime_files": runtime_files(root),
        "research_archive_checkers": archive_checkers(root),
        "external_crates": sorted(external, key=lambda entry: (entry["name"], entry["version"])),
        "editions": editions(root),
    }


def source_inputs(root, inventory):
    members = {}
    for name, member in inventory["members"].items():
        crate = root / member["path"]
        members[name] = source_digest(crate, member_files(crate))
    return {"member_sources": members,
            "compiled_files": [{**entry, "sha256": sha256(root / entry["path"])}
                               for entry in inventory["compiled_files"]]}


def check_inventory(root, record=None, target_dir=None):
    contents = (root / INVENTORY).read_bytes()
    declared = json.loads(contents)
    for field in ("compiled_files", "runtime_files", "research_archive_checkers"):
        for entry in declared[field]:
            shipped_path(entry["path"])
    current = derive_inventory(root)
    external = current["external_crates"]
    if len(external) != len(APPROVED_EXTERNAL) or {e["name"]: e["version"] for e in external} != APPROVED_EXTERNAL:
        raise PackageError("external crates differ from the four approved RTE.70 versions: " +
                           ", ".join(f'{e["name"]} {e["version"]}' for e in external))
    for entry in external:
        if entry["source"] != REGISTRY or not re.fullmatch(r"[0-9a-f]{64}", entry["checksum"] or ""):
            raise PackageError(f"invalid lock source or checksum for {entry['name']}")

    compiled = {(entry["path"], entry["tag"]) for entry in declared["compiled_files"]}
    for entry in current["compiled_files"]:
        key = (entry["path"], entry["tag"])
        if key not in compiled:
            raise PackageError(f"undeclared compiled-in file: {entry['path']} ({entry['tag']})")
    if contents != canonical(current):
        fields = ", ".join(key for key in current if declared.get(key) != current[key])
        raise PackageError(f"language inventory is out of date ({fields or 'canonical JSON'}); run inventory")
    if record is not None:
        data = json.loads(record.read_bytes())
        check_record_outputs(current, data, target_dir)
        for field, path in (("inventory_sha256", INVENTORY), ("lock_sha256", LOCK)):
            if data.get(field) != sha256(root / path):
                raise PackageError(f"build record has a stale {field}: {path}")
        expected = source_inputs(root, current)
        pending_compiled = {(entry["path"], entry["tag"]): entry["sha256"] for entry in expected["compiled_files"]}
        for entry in data.get("compiled_files", []):
            path, tag = entry["path"], entry["tag"]
            key = (path, tag)
            if key not in pending_compiled or entry.get("sha256") != pending_compiled.pop(key):
                raise PackageError(f"build record has a stale digest for compiled-in file: {path} ({tag})")
        if pending_compiled:
            path, tag = next(iter(pending_compiled))
            raise PackageError(f"build record lacks a digest for compiled-in file: {path} ({tag})")
        current_sources = expected["member_sources"]
        recorded_sources = data.get("member_sources", {})
        if not isinstance(recorded_sources, dict):
            raise PackageError("build record member_sources must be an object")
        for name in sorted(current_sources.keys() | recorded_sources.keys()):
            if name not in current_sources or recorded_sources.get(name) != current_sources[name]:
                raise PackageError(f"build record has a stale member source digest: {name}")
    return current


RECORD_IDENTITY = {"schema_version": int, "commit": str, "clean": bool, "rustc": str, "cargo": str,
                   "profile": str, "target": str}
LIBRARY_SUFFIXES = {".rlib", ".a", ".lib", ".so", ".dylib", ".dll"}


def check_record_outputs(inventory, data, target_dir):
    """A build record is complete (LP6-17): its build identity, every product output, and bytes equal to the build's."""
    if not isinstance(data, dict):
        raise PackageError("build record must be an object")
    for field, kind in RECORD_IDENTITY.items():
        value = data.get(field)
        if not isinstance(value, kind) or (isinstance(value, bool) and kind is not bool) or value == "":
            raise PackageError(f"build record lacks its {field}")
    if data["schema_version"] != 1:
        raise PackageError("build record has an unknown schema_version")
    # The commit is informational: it names the build's checkout for a reader. What binds the record to the checkout
    # being checked are its source, lock and inventory digests (check_inventory), so a record stays valid across a
    # later commit that changes no product input, and a checkout with other product inputs is refused whatever commit
    # the record names (LP6 integration read, minor 4).
    if not re.fullmatch(r"[0-9a-f]{40}", data["commit"]):
        raise PackageError("build record commit is not a full Git object name")
    if not data["clean"]:
        raise PackageError("build record names a checkout with uncommitted changes")
    if data["profile"] != "release":
        raise PackageError("build record profile is not release")
    if f"host: {data['target']}" not in data["rustc"].splitlines():
        raise PackageError("build record target is not the recorded rustc host")
    files = data.get("files")
    if not isinstance(files, list) or not files:
        raise PackageError("build record names no output files")
    if target_dir is None:
        raise PackageError("checking a build record needs --target-dir, the build's output directory")
    target_dir = Path(target_dir).resolve()
    products = {name: member for name, member in inventory["members"].items() if member["role"] == "product"}
    libraries = {name for name, member in products.items() if member["library"] is not None}
    binaries = {(name, binary) for name, member in products.items()
                for binary, entry in member["binaries"].items() if entry["role"] == "product"}
    seen_libraries, seen_binaries, paths = set(), set(), set()
    for entry in files:
        if not isinstance(entry, dict) or set(entry) != {"kind", "crate", "path", "sha256", "size"}:
            raise PackageError("build record has a malformed output entry")
        path = shipped_path(entry["path"])
        if path in paths:
            raise PackageError(f"build record names an output twice: {path}")
        paths.add(path)
        crate, kind = entry["crate"], entry["kind"]
        name = PurePosixPath(path).name
        if kind == "binary":
            binary = name[:-4] if name.endswith(".exe") else name
            if (crate, binary) not in binaries:
                raise PackageError(f"build record names an output that is not a product binary: {path}")
            seen_binaries.add((crate, binary))
        elif kind == "library":
            if crate not in libraries or PurePosixPath(path).suffix not in LIBRARY_SUFFIXES:
                raise PackageError(f"build record names an output that is not a product library: {path}")
            seen_libraries.add(crate)
        else:
            raise PackageError(f"build record has an unknown output kind: {kind}")
        built = target_dir / path
        if not built.is_file():
            raise PackageError(f"build output is missing from the target directory: {path}")
        size = entry["size"]
        if not isinstance(size, int) or isinstance(size, bool) or built.stat().st_size != size:
            raise PackageError(f"build output has another size than recorded: {path}")
        if sha256(built) != entry["sha256"]:
            raise PackageError(f"build output has another digest than recorded: {path}")
    missing = sorted((libraries - seen_libraries) | {f"{crate}/{binary}" for crate, binary in binaries - seen_binaries})
    if missing:
        raise PackageError("build record omits product outputs: " + ", ".join(missing))


def command_output(root, *command):
    return subprocess.check_output(command, cwd=root, text=True, encoding="utf-8").rstrip("\n")


def build_inputs(root, inventory):
    return {"commit": command_output(root, "git", "rev-parse", "HEAD"),
            "clean": not command_output(root, "git", "--no-optional-locks", "status", "--porcelain=v1",
                                        "--untracked-files=normal"),
            "inventory_sha256": sha256(root / INVENTORY), "lock_sha256": sha256(root / LOCK),
            **source_inputs(root, inventory)}


def build(root, target_dir, out):
    inventory = check_inventory(root)
    inputs = build_inputs(root, inventory)
    rust = root / "rust"
    rustc = command_output(rust, "rustc", "-vV")
    cargo = command_output(rust, "cargo", "-V")
    host = re.search(r"^host:\s+(\S+)$", rustc, re.M)
    if host is None:
        raise PackageError("rustc -vV did not report a host triple")
    target_dir = target_dir.resolve()
    products = {name: member for name, member in inventory["members"].items() if member["role"] == "product"}
    libraries = {name for name, member in products.items() if member["library"] is not None}
    binaries = {(name, binary) for name, member in products.items()
                for binary, entry in member["binaries"].items() if entry["role"] == "product"}
    command = ["cargo", "build", "--release", "--locked", "--offline", "--manifest-path", str(rust / "Cargo.toml"),
               "--target-dir", str(target_dir), "--target", host[1], "--message-format=json-render-diagnostics"]
    for name in sorted(products):
        command.extend(("-p", name))
    if libraries:
        command.append("--lib")
    for binary in sorted({binary for _, binary in binaries}):
        command.extend(("--bin", binary))
    messages = command_output(rust, *command)

    manifests = {(root / member["path"] / "Cargo.toml").resolve(): name for name, member in products.items()}
    files = {}
    seen_libraries = set()
    seen_binaries = set()
    for line in messages.splitlines():
        event = json.loads(line)
        if event["reason"] != "compiler-artifact":
            continue
        crate = manifests.get(Path(event["manifest_path"]).resolve())
        name = event["target"]["name"]
        if "bin" in event["target"]["kind"]:
            if (crate, name) not in binaries or not event["executable"]:
                continue
            kind, paths = "binary", [Path(event["executable"])]
            seen_binaries.add((crate, name))
        else:
            if crate not in libraries:
                continue
            kind = "library"
            paths = [Path(path) for path in event["filenames"] if Path(path).suffix in LIBRARY_SUFFIXES]
            if paths:
                seen_libraries.add(crate)
        for path in paths:
            relative = shipped_path(relative_path(target_dir, path))
            files[relative] = {"kind": kind, "crate": crate, "path": relative,
                               "sha256": sha256(path), "size": path.stat().st_size}
    if seen_libraries != libraries or seen_binaries != binaries:
        missing = (libraries - seen_libraries) | {f"{crate}/{binary}" for crate, binary in binaries - seen_binaries}
        raise PackageError("Cargo did not report product artifacts for " + ", ".join(sorted(missing)))
    if build_inputs(root, inventory) != inputs or check_inventory(root) != inventory:
        raise PackageError("checkout changed while building the language product")

    out.write_bytes(canonical({"schema_version": 1, **inputs, "rustc": rustc, "cargo": cargo,
                               "profile": "release", "target": host[1], "files": [files[path] for path in sorted(files)]}))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    inventory = commands.add_parser("inventory", help="derive the canonical inventory")
    inventory.add_argument("--check", action="store_true")
    checker = commands.add_parser("check", help="check the product inventory and optionally a build record")
    checker.add_argument("--record", type=Path)
    checker.add_argument("--target-dir", type=Path, help="the build's output directory, required with --record")
    builder = commands.add_parser("build", help="build the product offline and record the output files")
    builder.add_argument("--target-dir", type=Path, required=True)
    builder.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "inventory":
            path = ROOT / INVENTORY
            expected = canonical(derive_inventory(ROOT))
            if args.check:
                if path.read_bytes() != expected:
                    raise PackageError("language inventory is out of date; run inventory")
            else:
                path.write_bytes(expected)
        elif args.command == "check":
            check_inventory(ROOT, args.record, args.target_dir)
        else:
            build(ROOT, args.target_dir, args.out)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as exc:
        print(f"language package: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
