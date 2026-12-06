"""Copies the named packages' entries from a hashed requirements file into a new one, each line unchanged.

The Windows runner's startup script (tools/cloud/windows/startup.ps1) installs only CMake and Ninja from
tools/python/renderer-spike.txt. renderer/core/build.cmd needs those two, and the file also pins flip-evaluator, which
has no wheel for CPython 3.14 on Windows, so installing the whole file fails. Each entry keeps every hash the file
pins for it, so pip --require-hashes checks each wheel as it does for the whole file.

    python -I -B tools/cloud/requirements_subset.py <requirements> <out> <name> [<name> ...]

An entry is a `name==version` line ending in a backslash and its `--hash=sha256:` lines; the last hash line has no
backslash. The script refuses, and writes nothing, if a name is missing or pinned twice, or if its entry is not in
that form.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

PIN = re.compile(r"^([A-Za-z0-9][A-Za-z0-9._-]*)==")
HASH = re.compile(r"^\s+--hash=sha256:[0-9a-f]{64}( \\)?$")


class SubsetError(Exception):
    pass


def normalize(name: str) -> str:
    """The name as pip compares it (PEP 503)."""
    return re.sub(r"[-_.]+", "-", name).lower()


def subset(text: str, names: list[str]) -> str:
    """The entries of names, in the file's order, each line as the file has it."""
    wanted = {normalize(name) for name in names}
    entries: dict[str, list[str]] = {}
    current: str | None = None
    for line in text.splitlines():
        pin = PIN.match(line)
        if pin:
            current = normalize(pin.group(1))
            if current not in wanted:
                current = None
            elif current in entries:
                raise SubsetError(f"{pin.group(1)} is pinned twice")
            else:
                entries[current] = [line]
        elif current is not None and HASH.match(line):
            entries[current].append(line)
        else:
            current = None
    missing = sorted(wanted - entries.keys())
    if missing:
        raise SubsetError(f"no entry for {', '.join(missing)}")
    for name, lines in entries.items():
        hashes = lines[1:]
        if not hashes:
            raise SubsetError(f"{name} has no hash")
        if not lines[0].endswith(" \\") or any(not line.endswith(" \\") for line in hashes[:-1]) \
                or hashes[-1].endswith("\\"):
            raise SubsetError(f"{name}'s entry does not continue to its last hash")
    return "".join(line + "\n" for lines in entries.values() for line in lines)


USAGE = "usage: python -I -B tools/cloud/requirements_subset.py <requirements> <out> <name> [<name> ...]"


def main(argv: list[str]) -> int:
    if len(argv) < 3:
        print(USAGE, file=sys.stderr)
        return 2
    source, out, names = Path(argv[0]), Path(argv[1]), argv[2:]
    try:
        text = subset(source.read_text(encoding="utf-8"), names)
        out.write_text(text, encoding="utf-8", newline="\n")
    except (OSError, UnicodeError, SubsetError) as error:
        print(f"requirements_subset: {error}", file=sys.stderr)
        return 1
    print(f"wrote {out}: {', '.join(names)} from {source}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
