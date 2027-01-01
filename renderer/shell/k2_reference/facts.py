"""What a run's program is, read from the files of its own folder and not from what a file or a person says of it (tasks.json, G1). play.py
writes it into the run's seal and reads it again before every start.

    build       the build's identity, from the digests of all its parts (build_product.py)
    kernel      the name that the kernel gives itself, as c600-k2-judge wants it
    tables      the digests of the tables that lie in the host's library
    identity    the model's identity block, from the build's own solve
    jumble      the same with Jumble on, from the build's own crossing
    overlay     the digest of the folder `overlay` beside the build, the run's customisations, or null if there is none

The host has no call that tells its kernel and its tables. But its library holds every source of the kernel and each table word for word
(`include_bytes!`): so the names are made from this checkout, and only if the library has all these bytes. A program that was built
from others stops here, and so does a checkout that has moved on since the seal, whose judge would hold the solves against another kernel.

Standard library only.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import build_product  # noqa: E402
import check  # noqa: E402
import fixtures  # noqa: E402
import spend  # noqa: E402
from driver import Stop  # noqa: E402
from private_record import frames  # noqa: E402
from record import JOURNAL, sha  # noqa: E402

ROOT = check.ROOT
KERNEL = ROOT / "rust" / "c600-kernel"
TABLES = {"commands": "docs/progress/1.0/command-table.json", "policy": "rust/c600-check/policy/table-v3.json",
          "base tier": "rust/c600-check/policy/base-tier-v2.json"}
OVERLAY = "overlay"  # beside the build in the program's folder, and in a unit's world


def sources(text: str) -> dict[str, Path]:
    """The files whose bytes name the kernel, in their order (`SOURCES` in its lib.rs)."""
    listed = re.search(r"pub const SOURCES[^=]*= \[(.*?)\n\];", text, re.S)
    found = re.findall(r'\("([^"]+)", include_bytes!\("([^"]+)"\)\)', listed[1]) if listed else []
    if not found or len(found) != listed[1].count("include_bytes!"):
        raise Stop("fixture", "the kernel does not list its sources as it did")
    return {name: (KERNEL / "src" / place).resolve() for name, place in found}


def kernel(library: bytes, whose: str = "the program") -> str:
    """What `c600_kernel::build()` answers in this library, or in the judge, which holds the same sources."""
    held = {name: path.read_bytes() for name, path in sources((KERNEL / "src" / "lib.rs").read_text(encoding="utf-8")).items()}
    version = re.search(r'\[workspace\.package\][^\[]*?\nversion = "([^"]+)"', (ROOT / "rust" / "Cargo.toml").read_text(encoding="utf-8"))
    if not version or "version.workspace = true" not in held["c600-kernel/Cargo.toml"].decode("utf-8"):
        raise Stop("fixture", "the kernel does not give its version as it did")
    start = f"c600-kernel {version[1]} sources-sha256:"  # the compiler puts the version in, so this stands in the library in one piece
    if other := [name for name, data in (*held.items(), (f"version {version[1]}", start.encode("utf-8"))) if data not in library]:
        raise Stop("wrong identity", f"{whose} was built from another kernel than this checkout's: {other[0]}")
    listing = "".join(f"{sha(data)}  {name}\n" for name, data in held.items())
    return start + sha(listing.encode("utf-8"))


def judge(path: Path, found: dict) -> dict:
    """What the seal says of the judge, if it has the kernel of the program that this was `found` of. It holds each solve against its own kernel, and with
    another one it would refuse a unit only when that is over."""
    data = spend.data(path)
    if (own := kernel(data, "the judge")) != found["kernel"]:
        raise Stop("wrong identity", "the judge was built from another kernel than the program")
    return {"digest": sha(data), "kernel": own}


def tables(library: bytes) -> dict[str, str]:
    held = {name: (ROOT / place).read_bytes() for name, place in TABLES.items()}
    if other := [name for name, data in held.items() if data not in library]:
        raise Stop("wrong identity", f"the program was built with another table than this checkout's: {', '.join(other)}")
    return {name: sha(data) for name, data in held.items()}


def models(build: Path) -> tuple[dict, dict]:
    """The identity blocks of the model, as the program itself wrote them into the two solves that every build holds."""
    solves = [frames((build / build_product.fixture_session(puzzle) / JOURNAL).read_bytes()) for puzzle in ("jumble-off", "jumble-on")]
    full = next((frame.get("identity") for _, frame in solves[0]), None)
    crossed = (frame["transaction"].get("crossing") for _, frame in solves[1] if frame.get("transaction"))
    jumble = next((one.get("identity") for one in crossed if one), None)
    if not isinstance(full, dict) or not isinstance(jumble, dict):
        raise Stop("fixture", "the build's own solves do not say which model they are of")
    return full, jumble


def built(program: Path) -> Path:
    """The one build in the program's folder. There is no other, so that the command cannot start another."""
    hosts = [path for path in program.rglob(Path(build_product.HOST_DLL).name) if path.is_file()]
    if len(hosts) != 1:
        raise Stop("fixture", f"the program's folder holds not one product build, but {len(hosts)}")
    return hosts[0].parents[1]


def read(program: Path) -> dict:
    """All of it."""
    build = built(program)
    try:
        parts = {name: sha(spend.data(path)) for name, path in build_product.part_paths(build).items()}
        library, (full, jumble) = spend.data(build / build_product.HOST_DLL), spend.retry_busy(lambda: models(build))
    except spend.ANSWERS as error:  # another error of the disk says nothing of what the folder holds, and passes through
        raise Stop("fixture", f"the program's folder holds no whole product build: {type(error).__name__}") from None
    overlay = program / OVERLAY
    return {"build": build_product.identity(parts), "kernel": kernel(library), "tables": tables(library), "identity": full, "jumble": jumble,
            "overlay": spend.retry_busy(lambda: fixtures.digest(overlay)) if overlay.is_dir() else None}
