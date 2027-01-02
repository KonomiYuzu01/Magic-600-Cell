"""Generate the six style floor-plan files from docs/progress/1.0/k2-style-parts.json.

Each output file `tools/looklab/data/design/styles/<id>/plans.json` uses the
`magic600-style-plans` version 1 format read by `FloorPlan.cs` (`PlanSet.Parse`),
writing only the fields that `FloorPlan.cs` reads and omitting drawing-only
metadata (`drawn`, `beside`, `sheet`, `state`, `left_out`, `third.drawn`).

  python tools/design/style_plans.py [--root <folder>]
  python tools/design/style_plans.py [--root <folder>] --check
"""
from __future__ import annotations

import argparse
import importlib
import json
import sys
from pathlib import Path
from typing import Any

DEFAULT_ROOT = Path(__file__).resolve().parents[2]
PARTS_REL = Path("docs/progress/1.0/k2-style-parts.json")
STYLES_REL = Path("tools/looklab/data/design/styles")
SHARED_SMALL = ("jumble", "page")


def load_checker(root: Path):
    """Import tools/design/check_style_parts.py without copying its code."""
    candidates = [
        Path(__file__).resolve().parent,
        root / "tools/design",
    ]
    # Fallback when running directly from s5-plans/out/tools/design against a root
    # that does not contain tools/design/check_style_parts.py.
    if len(Path(__file__).resolve().parents) > 3:
        candidates.append(Path(__file__).resolve().parents[3] / "input/tools/design")

    for folder in candidates:
        if (folder / "check_style_parts.py").is_file():
            folder_str = str(folder)
            if folder_str not in sys.path:
                sys.path.insert(0, folder_str)
            break
    return importlib.import_module("check_style_parts")


def clean_node(node: dict[str, Any]) -> dict[str, Any]:
    """Return a tree node containing only fields read by FloorPlan.cs Node()."""
    out: dict[str, Any] = {}
    if "mount" in node:
        out["mount"] = node["mount"]
    if "seat" in node:
        out["seat"] = node["seat"]
        out["shape"] = node["shape"]
        out["parts"] = list(node["parts"])
        if "together" in node:
            out["together"] = list(node["together"])
        return out
    if "base" in node:
        out["base"] = clean_node(node["base"])
        out["on"] = [
            {"at": item["at"], "z": item["z"], "node": clean_node(item["node"])}
            for item in node["on"]
        ]
        return out
    side = "row" if "row" in node else "col"
    out[side] = [[share, clean_node(child)] for share, child in node[side]]
    return out


def clean_third(third: dict[str, Any]) -> dict[str, Any]:
    """Return a third-view block containing only fields read by FloorPlan.cs Opens()."""
    out: dict[str, Any] = {
        "in": third["in"],
        "side": third["side"],
        "share": third["share"],
    }
    if "from" in third:
        out["from"] = list(third["from"])
    return out


def clean_plan(plan: dict[str, Any]) -> dict[str, Any]:
    """Return a plan entry containing only fields read by FloorPlan.cs Read()."""
    out: dict[str, Any] = {
        "style": plan["style"],
        "room": plan["room"],
        "jumble": plan["jumble"],
        "gives": [[seat, to] for seat, to in plan["gives"]],
        "small": plan["small"],
        "tree": clean_node(plan["tree"]),
    }
    if "third" in plan:
        out["third"] = clean_third(plan["third"])
    return out


def clean_small(small: dict[str, Any]) -> dict[str, Any]:
    """Return a small-plan entry containing only fields read by FloorPlan.cs Read()."""
    return {
        "gives": [[seat, to] for seat, to in small["gives"]],
        "tree": clean_node(small["tree"]),
    }


def collect_shapes(
    doc: dict[str, Any],
    style_plans: list[dict[str, Any]],
    style_small: dict[str, dict[str, Any]],
    checker: Any,
) -> dict[str, dict[str, list[int]]]:
    """Collect the shapes used by this style's plans, small plans, gives, and third view."""
    used: set[tuple[str, str]] = set()
    all_shapes: dict[str, dict[str, list[int]]] = doc["shapes"]

    def scan_tree(tree: dict[str, Any], gives: list[list[str]]) -> None:
        for leaf in checker.leaves(tree):
            used.add((leaf["seat"], leaf["shape"]))
        for seat, to in gives:
            if to in all_shapes.get(seat, {}):
                used.add((seat, to))

    for plan in style_plans:
        scan_tree(plan["tree"], plan["gives"])
    for entry in style_small.values():
        scan_tree(entry["tree"], entry["gives"])

    # Every style can open a third view (via `third` or `views: beside`).
    if "view" in all_shapes.get("third", {}):
        used.add(("third", "view"))
    if "beside" in all_shapes.get("views", {}):
        used.add(("views", "beside"))

    out: dict[str, dict[str, list[int]]] = {}
    for seat, shape in sorted(used):
        out.setdefault(seat, {})[shape] = list(all_shapes[seat][shape])
    return out


def build_style_doc(doc: dict[str, Any], style_id: str, checker: Any) -> dict[str, Any]:
    """Build the `magic600-style-plans` version 1 dictionary for one style."""
    room_order = {key: i for i, key in enumerate(checker.ROOMS)}
    raw_plans = [p for p in doc["plans"] if p["style"] == style_id]
    raw_plans.sort(key=lambda p: room_order.get((p["room"], p["jumble"]), len(room_order)))

    small_names = sorted(
        {name for name in doc["small"] if name.startswith(style_id + ".")}
        | {p["small"] for p in raw_plans}
        | {name for name in SHARED_SMALL if name in doc["small"]}
    )
    raw_small = {name: doc["small"][name] for name in small_names}

    return {
        "format": "magic600-style-plans",
        "version": 1,
        "style": style_id,
        "shapes": collect_shapes(doc, raw_plans, raw_small, checker),
        "small": {name: clean_small(raw_small[name]) for name in small_names},
        "plans": [clean_plan(p) for p in raw_plans],
    }


def render(payload: dict[str, Any]) -> bytes:
    """Serialize deterministically: sorted keys, two-space indent, single trailing LF."""
    text = json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    return text.encode("utf-8")


def generate_all(doc: dict[str, Any], checker: Any) -> tuple[dict[str, bytes], list[str]]:
    """Validate `doc` with check_style_parts.faults() and render all six style files."""
    faults = checker.faults(doc)
    if faults:
        return {}, faults
    styles = [s["id"] for s in doc["styles"]]
    rendered = {style_id: render(build_style_doc(doc, style_id, checker)) for style_id in styles}
    return rendered, []


def first_diff_line(expected: bytes, actual: bytes) -> tuple[int, str, str]:
    """Return (1-based line number, expected line, actual line) for the first difference."""
    exp_lines = expected.splitlines(keepends=True)
    act_lines = actual.splitlines(keepends=True)
    for idx in range(max(len(exp_lines), len(act_lines))):
        exp = exp_lines[idx] if idx < len(exp_lines) else b"<EOF>"
        act = act_lines[idx] if idx < len(act_lines) else b"<EOF>"
        if exp != act:
            return (
                idx + 1,
                exp.decode("utf-8", "replace"),
                act.decode("utf-8", "replace"),
            )
    return 1, "", ""


def run(root: Path, check: bool = False, parts_path: Path | None = None) -> int:
    checker = load_checker(root)
    source = parts_path if parts_path is not None else root / PARTS_REL
    doc = json.loads(source.read_text(encoding="utf-8"))
    rendered, faults = generate_all(doc, checker)
    if faults:
        for fault in faults:
            print(fault, file=sys.stderr)
        return 1

    styles_dir = root / STYLES_REL
    if check:
        errors: list[str] = []
        for style_id, expected in rendered.items():
            target = styles_dir / style_id / "plans.json"
            if not target.is_file():
                errors.append(f"{style_id}: missing {target}")
                continue
            actual = target.read_bytes()
            if actual != expected:
                line_no, exp_line, act_line = first_diff_line(expected, actual)
                errors.append(
                    f"{style_id}: differs at line {line_no}: expected {exp_line!r}, got {act_line!r}"
                )
        if errors:
            for err in errors:
                print(err, file=sys.stderr)
            return 1
        print(f"{len(rendered)} style plans match")
        return 0

    for style_id, data in rendered.items():
        target = styles_dir / style_id / "plans.json"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    print(f"wrote {len(rendered)} style plans to {styles_dir}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=DEFAULT_ROOT,
        help="Repository root folder (default: two levels above tools/design)",
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="Write nothing; fail with the style and first differing line if any file differs",
    )
    parser.add_argument(
        "--parts",
        type=Path,
        default=None,
        help="Optional explicit path to k2-style-parts.json (default: <root>/docs/progress/1.0/k2-style-parts.json)",
    )
    args = parser.parse_args(argv)
    return run(args.root.resolve(), check=args.check, parts_path=args.parts.resolve() if args.parts else None)


if __name__ == "__main__":
    sys.exit(main())
