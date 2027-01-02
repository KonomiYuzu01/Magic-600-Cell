#!/usr/bin/env python3
"""The signs of the three families, made from the strokes in signs_a.py, signs_b.py and signs_c.py.

    python tools/design/signs/build_signs.py            compares the files of the repository with what the scripts make
    python tools/design/signs/build_signs.py --write    writes them

To change a sign, change its strokes here and write the files; tools/design/check_signs.py looks at both. The format is in
docs/progress/1.0/k2-style-format.md, section 10."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from signs_a import get_signs_a
from signs_b import get_signs_b
from signs_c import get_signs_c

STYLES = Path(__file__).resolve().parents[2] / "looklab" / "data" / "design" / "styles"

FAMILIES: list[dict[str, Any]] = [
    {"id": "plain", "grid": 24, "simpleGrid": 16, "pen": 1.5, "simplePen": 1.25, "ends": "butt", "corner": "miter"},
    {"id": "graphite", "grid": 24, "simpleGrid": 16, "pen": 1.5, "simplePen": 1.25, "ends": "square", "corner": "bevel"},
    {"id": "paper", "grid": 24, "simpleGrid": 16, "pen": 1.5, "simplePen": 1.25, "ends": "round", "corner": "round"},
]


def collect_all_signs() -> dict[str, tuple[str | None, str | None, Any]]:
    merged: dict[str, tuple[str | None, str | None, Any]] = {}
    for part in (get_signs_a(), get_signs_b(), get_signs_c()):
        for k, v in part.items():
            if k in merged:
                raise ValueError(f"Duplicate sign definition: {k}")
            merged[k] = v
    return merged


def build_family_dict(fam: dict[str, Any], registry: dict[str, tuple[str | None, str | None, Any]]) -> dict[str, Any]:
    style = fam["id"]
    signs_out: dict[str, Any] = {}
    for name in sorted(registry.keys()):
        kind, mirror, fn = registry[name]
        full, simple = fn(style)
        entry: dict[str, Any] = {"kind": kind}
        if mirror is not None:
            entry["mirror"] = mirror
        entry["full"] = full
        entry["simple"] = simple
        signs_out[name] = entry

    return {
        "format": "magic600-style-icons",
        "version": 1,
        "id": style,
        "grid": fam["grid"],
        "simpleGrid": fam["simpleGrid"],
        "pen": fam["pen"],
        "simplePen": fam["simplePen"],
        "ends": fam["ends"],
        "corner": fam["corner"],
        "signs": signs_out,
    }


def text_of(family: dict[str, Any]) -> str:
    """The file of one family, as it stands in the repository."""
    registry = collect_all_signs()
    return json.dumps(build_family_dict(family, registry), indent=2) + "\n"


def path_of(family: dict[str, Any]) -> Path:
    return STYLES / family["id"] / "icons.json"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="write the three files; without it they are only compared")
    write, code = parser.parse_args(argv).write, 0
    for family in FAMILIES:
        path, made = path_of(family), text_of(family).encode("utf-8")
        same = path.is_file() and path.read_bytes() == made
        if write and not same:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(made)
        print(f"{family['id']}: " + ("as the scripts make it" if same else "written" if write else "differs from what the scripts make"))
        code |= not same and not write
    return code


if __name__ == "__main__":
    raise SystemExit(main())
