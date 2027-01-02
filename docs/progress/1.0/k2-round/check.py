#!/usr/bin/env python3
"""Keeps the books of the last K2 round: every number in one piece, every item of every source with a number or a reason."""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
NUMBER = re.compile(r"(?<![\w.-])([A-Z][A-Z0-9]*(?:-[A-Z]+)*\.\d+)(?![\w]|\.\d)")
ITEM = re.compile(r"^\s*(?:[-*]\s+|\|\s*)?\*{0,2}([A-Z][A-Z0-9]*(?:-[A-Z]+)*\.\d+)\*{0,2}[.:)]?(?=[\s|*])")
REASONS = ("done:", "stage3:", "out:", "owner:")


def sections(text: str) -> dict[str, list[str]]:
    """The lines under each heading of the second level, by the heading's first words in small letters."""
    found: dict[str, list[str]] = {}
    name = ""
    for line in text.splitlines():
        if line.startswith("## "):
            name = re.sub(r"^[\d.\s]+", "", line[3:]).strip().lower()
            found.setdefault(name, [])
        else:
            found.setdefault(name, []).append(line)
    return found


def part(found: dict[str, list[str]], start: str) -> list[str]:
    return [line for name, lines in found.items() if name.startswith(start) for line in lines]


def spans(line: str) -> list[str]:
    """The numbers that a line names, `P6.3 to P6.7` and `P6.3-P6.7` with all between them."""
    wide = re.sub(r"([A-Z][A-Z0-9]*(?:-[A-Z]+)*)\.(\d+)\s*(?:to|-|\.\.)\s*(?:\1\.)?(\d+)(?![\d.])",
                  lambda m: ", ".join(f"{m[1]}.{n}" for n in range(int(m[2]), int(m[3]) + 1)), line)
    return NUMBER.findall(wide)


def read() -> tuple[dict[str, set[str]], list[str]]:
    packages, wrong = {}, []
    for path in sorted(HERE.glob("*.md")):
        if path.name in ("README.md", "DUET.md", "DUET-STATUS.md"):
            continue
        name, found = path.stem, sections(path.read_text(encoding="utf-8"))
        listed = [m[1] for line in part(found, "to build") if (m := ITEM.match(line)) and m[1].rsplit(".", 1)[0] == name]
        doubled = {n for n in listed if listed.count(n) > 1}
        if doubled:
            wrong.append(f"{name}: numbered twice: {', '.join(sorted(doubled))}")
        if not listed:
            wrong.append(f"{name}: no numbered point under `To build`")
        pieces = [n for line in part(found, "cut into pieces") for n in spans(line) if n.rsplit(".", 1)[0] == name]
        for number in sorted(set(listed), key=lambda n: int(n.rsplit(".", 1)[1])):
            if pieces.count(number) != 1:
                wrong.append(f"{number}: stands in {pieces.count(number)} pieces")
        wrong += [f"{number}: in a piece and not under `To build`" for number in sorted(set(pieces) - set(listed))]
        for need in ("must never happen", "done when", "meets others"):
            if not part(found, need):
                wrong.append(f"{name}: nothing under `{need}`")
        packages[name] = set(listed)
    return packages, wrong


def registers(packages: dict[str, set[str]]) -> tuple[int, list[str]]:
    rows, wrong = 0, []
    every = set().union(*packages.values()) if packages else set()
    for path in sorted(HERE.glob("register-*.tsv")):
        for at, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line.strip() or line.startswith("source\t"):
                continue
            rows += 1
            cells = line.split("\t")
            where = f"{path.name}:{at}"
            if len(cells) < 3 or not cells[2].strip():
                wrong.append(f"{where}: no number and no reason")
                continue
            target = cells[2].strip()
            named = [n for n in spans(target)]
            if "to:" in target:
                wrong.append(f"{where}: `{target}` was not taken in yet")
            elif named:
                wrong += [f"{where}: {n} is no number of a package" for n in named if n not in every]
            elif not target.startswith(REASONS) or len(target.split(":", 1)[1].strip()) < 3:
                wrong.append(f"{where}: `{target[:60]}` is neither a number nor a reason")
    return rows, wrong


def state(packages: dict[str, set[str]]) -> tuple[set[str], list[str]]:
    path, done, wrong = HERE / "state.tsv", set(), []
    every = set().union(*packages.values()) if packages else set()
    for at, line in enumerate(path.read_text(encoding="utf-8").splitlines() if path.exists() else [], 1):
        if not line.strip() or line.startswith("number\t"):
            continue
        cells = line.split("\t")
        if cells[0] not in every or len(cells) < 3 or not cells[1].strip() or not cells[2].strip():
            wrong.append(f"state.tsv:{at}: a number of a package, a commit or decision, and what was tried")
        done.add(cells[0])
    return done, wrong


def main(args: list[str]) -> int:
    packages, wrong = read()
    rows, more = registers(packages)
    done, last = state(packages)
    wrong += more + last
    if "--open" in args:
        wanted = [a for a in args if not a.startswith("-")]
        for name, numbers in packages.items():
            left = sorted(numbers - done, key=lambda n: int(n.rsplit(".", 1)[1]))
            if left and (not wanted or name in wanted):
                print(f"{name}: {len(left)} of {len(numbers)} open: {' '.join(n.rsplit('.', 1)[1] for n in left)}")
        return 0
    print(f"{len(packages)} packages, {sum(map(len, packages.values()))} numbers, {rows} rows of the registers, {len(done)} done")
    for line in wrong:
        print("  " + line)
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
