"""Unit tests for tools/design/style_plans.py and the six generated plans.json files."""
from __future__ import annotations

import copy
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

OUT_ROOT = Path(__file__).resolve().parents[1]
STYLE_PLANS_SCRIPT = OUT_ROOT / "tools/design/style_plans.py"
OUTPUT_STYLES_DIR = OUT_ROOT / "tools/looklab/data/design/styles"

if (OUT_ROOT / "docs/progress/1.0/k2-style-parts.json").is_file():
    DATA_ROOT = OUT_ROOT
else:
    DATA_ROOT = OUT_ROOT.parent / "input"

PARTS_FILE = DATA_ROOT / "docs/progress/1.0/k2-style-parts.json"
PLAIN_PLANS_FILE = DATA_ROOT / "tools/looklab/data/design/styles/plain/plans.json"
CHECKER_DIR = DATA_ROOT / "tools/design"

STYLES = (
    "graphite",
    "graphite-expanded",
    "graphite-bold",
    "paper",
    "paper-expanded",
    "paper-bold",
)

# Mirrors Seats.All / Seats.IsView / Seats.Stays and Parts.Knows referenced by FloorPlan.cs.
KNOWN_SEATS = frozenset(
    "views third corner over under aside lookup page band keys hand bar tools".split()
)
VIEW_SEATS = frozenset({"views", "third", "corner"})
STAY_SEATS = frozenset({"views", "corner", "band", "keys"})
ROOMS = frozenset({"Solve", "Write", "Research", "Review"})
KNOWN_PARTS = frozenset(
    (
        "global local further rail map gauges steps commit stops piece locks shelf "
        "source stencil timeline notebook box claim examples dial repairs capmap "
        "finish day handover help keymap console settings bar tools band keys functions "
        "history problems tasks script_panel"
    ).split()
)
NAMED_POINT_RE = re.compile(r"^[a-z]+(\.[a-z0-9]+)+$")


class ParseError(ValueError):
    """Raised when a plans.json document violates a top-level or structural FloorPlan.cs rule."""


def _is_int32(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and -(2**31) <= value <= 2**31 - 1


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _require_obj(value: Any, name: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ParseError(f"{name}: object required")
    return value


def _require_keys(obj: dict[str, Any], name: str, expected: set[str]) -> None:
    actual = set(obj.keys())
    if actual != expected:
        raise ParseError(f"{name}: unexpected keys {sorted(actual ^ expected)}")


def _require_text(obj: dict[str, Any], key: str) -> str:
    if key not in obj or not isinstance(obj[key], str) or not obj[key]:
        raise ParseError(f"{key}: nonempty string required")
    return obj[key]


def _require_string(value: Any, name: str) -> str:
    if not isinstance(value, str) or not value:
        raise ParseError(f"{name}: nonempty string required")
    return value


def _require_strings(value: Any, name: str) -> list[str]:
    if not isinstance(value, list) or not value:
        raise ParseError(f"{name}: nonempty array of strings required")
    return [_require_string(item, name) for item in value]


def _require_numbers(value: Any, name: str, count: int) -> tuple[int, ...]:
    if not isinstance(value, list) or len(value) != count or not all(_is_number(x) for x in value):
        raise ParseError(f"{name}: array of {count} numbers required")
    return tuple(int(x) for x in value)


def _parse_node(value: Any) -> dict[str, Any]:
    """Mirror FloorPlan.cs Node(JsonElement value) (lines 198-215)."""
    obj = _require_obj(value, "node")
    # FloorPlan.cs L200: optional `mount` must be a string.
    mount = _require_string(obj["mount"], "mount") if "mount" in obj else None
    extra_mount = {"mount"} if mount is not None else set()

    # FloorPlan.cs L202-206: leaf node (`seat`, `shape`, `parts`, optional `together`, optional `mount`).
    if "seat" in obj:
        expected = {"seat", "shape", "parts"} | extra_mount
        if "together" in obj:
            expected.add("together")
        _require_keys(obj, "leaf", expected)  # L204: J.Keys(value, "leaf", ...)
        return {
            "kind": "leaf",
            "seat": _require_text(obj, "seat"),  # L205: J.Text(value, "seat")
            "shape": _require_text(obj, "shape"),  # L205: J.Text(value, "shape")
            "parts": _require_strings(obj["parts"], "parts"),  # L205: J.Strings(..., "parts")
            "together": _require_strings(obj["together"], "together") if "together" in obj else [],  # L205
            "mount": mount,
        }

    # FloorPlan.cs L207-211: mounted node (`base`, `on`, optional `mount`).
    if "base" in obj:
        _require_keys(obj, "base", {"base", "on"} | extra_mount)  # L209: J.Keys(value, "base", ...)
        if not isinstance(obj["on"], list):
            raise ParseError("on: array required")
        on_items = []
        for item in obj["on"]:
            entry = _require_obj(item, "on")
            _require_keys(entry, "on", {"at", "z", "node"})  # L210: J.Keys(one, "on", "at", "z", "node")
            if not _is_int32(entry["z"]):  # L210: one.GetProperty("z").GetInt32()
                raise ParseError("z: int32 required")
            on_items.append(
                {
                    "at": _require_text(entry, "at"),  # L210: J.Text(one, "at")
                    "z": entry["z"],
                    "node": _parse_node(entry["node"]),  # L210: Node(one.GetProperty("node"))
                }
            )
        return {"kind": "on", "base": _parse_node(obj["base"]), "on": on_items, "mount": mount}

    # FloorPlan.cs L212-215: box node (`row` or `col`, optional `mount`).
    row = "row" in obj  # L212
    side = "row" if row else "col"  # L212
    _require_keys(obj, side, {side} | extra_mount)  # L213: J.Keys(value, side, keys(side))
    line = obj[side]  # L214
    if not isinstance(line, list):
        raise ParseError(f"{side}: array required")
    children = []
    for item in line:
        if not isinstance(item, list) or len(item) < 2 or not _is_int32(item[0]):  # L215: one[0].GetInt32(), Node(one[1])
            raise ParseError(f"{side}: [int, node] pair required")
        children.append((item[0], _parse_node(item[1])))
    return {"kind": "box", "row": row, "of": children, "mount": mount}


def _parse_steps(value: Any) -> list[tuple[str, str]]:
    """Mirror FloorPlan.cs Steps(JsonElement value) (line 217)."""
    if not isinstance(value, list):
        raise ParseError("gives: array required")
    steps = []
    for item in value:
        if not isinstance(item, list) or len(item) < 2:
            raise ParseError("gives: [seat, to] pair required")
        steps.append((_require_string(item[0], "gives"), _require_string(item[1], "gives")))
    return steps


def _parse_opens(value: Any, strict_no_unread: bool) -> dict[str, Any]:
    """Mirror FloorPlan.cs Opens(JsonElement value) (lines 186-190)."""
    obj = _require_obj(value, "third")
    if strict_no_unread:
        allowed = {"in", "side", "share"} | ({"from"} if "from" in obj else set())
        _require_keys(obj, "third", allowed)
    # FloorPlan.cs L188: optional `from` is 2 numbers, defaults to [0, 0].
    from_size = _require_numbers(obj["from"], "from", 2) if "from" in obj else (0, 0)
    # FloorPlan.cs L189: `in` (text), `side` (text), `share` (int32).
    if "share" not in obj or not _is_int32(obj["share"]):
        raise ParseError("share: int32 required")
    return {
        "in": _require_text(obj, "in"),
        "side": _require_text(obj, "side"),
        "share": obj["share"],
        "from": from_size,
    }


def _leaves(node: dict[str, Any]) -> list[dict[str, Any]]:
    """Mirror PlanNode.Leaves() (FloorPlan.cs line 18)."""
    if node["kind"] == "leaf":
        return [node]
    if node["kind"] == "on":
        return _leaves(node["base"]) + [leaf for item in node["on"] for leaf in _leaves(item["node"])]
    return [leaf for _, child in node["of"] for leaf in _leaves(child)]


def _free_leaves(node: dict[str, Any]) -> list[dict[str, Any]]:
    """Mirror PlanSet.Free(PlanNode) (FloorPlan.cs line 374)."""
    if node["kind"] == "leaf":
        return [node]
    if node["kind"] == "on":
        return _free_leaves(node["base"])
    return [leaf for _, child in node["of"] for leaf in _free_leaves(child)]


def _check_shares(name: str, node: dict[str, Any]) -> list[str]:
    """Mirror FloorPlan.cs Shares(string name, PlanNode node) (lines 247-256)."""
    faults: list[str] = []
    if node["kind"] == "box":
        shares = [share for share, _ in node["of"]]
        # FloorPlan.cs L249: shares must sum to 100 and each share must be > 0.
        if sum(shares) != 100 or any(share <= 0 for share in shares):
            side = "row" if node["row"] else "column"
            faults.append(f"{name}: the shares of a {side} make {sum(shares)}, not 100")
        for _, child in node["of"]:
            faults.extend(_check_shares(name, child))
    elif node["kind"] == "on":
        # FloorPlan.cs L252: nothing may stand on a view (views, third, corner).
        if any(leaf["seat"] in VIEW_SEATS for leaf in _leaves(node["base"])):
            faults.append(f"{name}: something stands on a view")
        # FloorPlan.cs L253: every `at` point must match ^[a-z]+(\.[a-z0-9]+)+$.
        for item in node["on"]:
            if not NAMED_POINT_RE.match(item["at"]):
                faults.append(f"{name}: {item['at']} is no named point")
        faults.extend(_check_shares(name, node["base"]))
        for item in node["on"]:
            faults.extend(_check_shares(name, item["node"]))
    return faults


def _check_wrong(
    name: str,
    tree: dict[str, Any],
    gives: list[tuple[str, str]],
    room: str | None,
    known_size,
) -> list[str]:
    """Mirror FloorPlan.cs Wrong(name, tree, gives, room, size) (lines 222-245)."""
    faults: list[str] = []
    held = _leaves(tree)
    shown = [part for leaf in held for part in leaf["parts"]]
    for leaf in held:
        seat, shape = leaf["seat"], leaf["shape"]
        # FloorPlan.cs L227: leaf.Seat must be in Seats.All.
        if seat not in KNOWN_SEATS:
            faults.append(f"{name}: {seat} is no seat")
        # FloorPlan.cs L228: (leaf.Seat, leaf.Shape) must exist in shapes or behind.
        elif known_size(seat, shape) is None:
            faults.append(f"{name}: seat {seat} has no shape {shape}")
        # FloorPlan.cs L229: every part must be known to Parts.Knows.
        for part in leaf["parts"]:
            if part not in KNOWN_PARTS:
                faults.append(f"{name}: {part} is no part")
        # FloorPlan.cs L230: `stops` and `dial` must never share a seat.
        if "stops" in leaf["parts"] and "dial" in leaf["parts"]:
            faults.append(f"{name}: the slider of the preview and the dial of turns share {seat}")
        # FloorPlan.cs L231: `together` rules (>= 2 distinct parts, non-view seat, subset of leaf.Parts).
        together = leaf["together"]
        if together and (
            len(together) < 2
            or seat in VIEW_SEATS
            or len(set(together)) < len(together)
            or set(together) - set(leaf["parts"])
        ):
            faults.append(f"{name}: in {seat} {' and '.join(together)} cannot stand together")

    # FloorPlan.cs L234: no seat twice except `views` and `over` (which may stand up to twice).
    seat_list = [leaf["seat"] for leaf in held]
    for seat in dict.fromkeys(seat_list):
        count = seat_list.count(seat)
        if count > 1 and (seat not in ("views", "over") or count > 2):
            faults.append(f"{name}: seat {seat} stands twice")

    # FloorPlan.cs L235: no part twice across leaves.
    for part in dict.fromkeys(shown):
        if shown.count(part) > 1:
            faults.append(f"{name}: {part} stands twice")

    # FloorPlan.cs L236: a room plan must include global, local, bar, tools, band, keys.
    if room is not None:
        for required in ("global", "local", "bar", "tools", "band", "keys"):
            if required not in shown:
                faults.append(f"{name}: no {required}")

    # FloorPlan.cs L237: Solve cannot use `corner`.
    if room == "Solve" and any(leaf["seat"] == "corner" for leaf in held):
        faults.append(f"{name}: the views are large in Solve")

    # FloorPlan.cs L238-242: every step in `gives` must name a seat in the tree, a known shape or `drawer`, and not a STAY seat.
    for seat, to in gives:
        if seat not in seat_list or (to != "drawer" and known_size(seat, to) is None):
            faults.append(f"{name}: {seat} cannot give way to {to}")
        if seat in STAY_SEATS:
            faults.append(f"{name}: {seat} never gives way")

    # FloorPlan.cs L243: box shares and mounted-node rules.
    faults.extend(_check_shares(name, tree))
    return faults


def parse_plan_set(
    text: str,
    behind: dict[str, Any] | None = None,
    *,
    strict_no_unread: bool = False,
) -> dict[str, Any]:
    """Python reader mirroring FloorPlan.cs PlanSet.Parse (L130-138) and PlanSet.Read (L141-182).

    When `strict_no_unread` is True, also rejects any key in `small[*]`, `plans[*]`, or `third`
    that FloorPlan.cs does not read (beyond the J.Keys checks FloorPlan.cs already performs on
    root and tree nodes).
    """
    try:
        root = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ParseError(str(exc)) from exc

    # FloorPlan.cs L132-137: root object, exact key set, format, version == 1, style.
    root = _require_obj(root, "document")
    expected_root = {"format", "version", "style", "plans"}
    for optional in ("shapes", "small"):
        if optional in root:
            expected_root.add(optional)
    _require_keys(root, "document", expected_root)  # L134
    if _require_text(root, "format") != "magic600-style-plans":  # L135
        raise ParseError("format: expected magic600-style-plans")
    if not _is_int32(root["version"]) or root["version"] != 1:  # L136
        raise ParseError("version: only version 1 is supported")
    style = _require_text(root, "style")  # L137

    # FloorPlan.cs L141-182: PlanSet.Read
    faults: list[str] = []
    shapes: dict[str, dict[str, tuple[int, int]]] = {}
    # FloorPlan.cs L145-148: `shapes` maps seat -> shape -> [w, h].
    if "shapes" in root:
        forms = _require_obj(root["shapes"], "shapes")
        for seat_name, seat_shapes in forms.items():
            seat_map = _require_obj(seat_shapes, seat_name)
            shapes[seat_name] = {
                shape_name: _require_numbers(size, shape_name, 2)
                for shape_name, size in seat_map.items()
            }

    # FloorPlan.cs L149: shape lookup falls back to `behind`.
    def known_size(seat: str, shape: str) -> tuple[int, int] | None:
        if seat in shapes and shape in shapes[seat]:
            return shapes[seat][shape]
        if behind is not None and seat in behind["shapes"] and shape in behind["shapes"][seat]:
            return behind["shapes"][seat][shape]
        return None

    small: dict[str, tuple[dict[str, Any], list[tuple[str, str]]]] = {}
    # FloorPlan.cs L151-164: `small` plans map name -> {tree, gives}.
    if "small" in root:
        less = _require_obj(root["small"], "small")
        for small_name, entry in less.items():
            label = "small plan " + small_name
            try:
                entry_obj = _require_obj(entry, label)
                if strict_no_unread:
                    _require_keys(entry_obj, label, {"tree", "gives"})
                tree = _parse_node(entry_obj["tree"])  # L155
                gives = _parse_steps(entry_obj["gives"])  # L155
                wrong = _check_wrong(label, tree, gives, None, known_size)  # L156
                # FloorPlan.cs L157-161, L294: `<style>.focus` must contain global and local and no corner.
                if small_name.endswith(".focus"):
                    held = _leaves(tree)
                    shown = {p for leaf in held for p in leaf["parts"]}
                    for req in ("global", "local"):
                        if req not in shown:
                            wrong.append(f"{label}: no {req}")
                    if any(leaf["seat"] == "corner" for leaf in held):
                        wrong.append(f"{label}: the views are large in focus mode")
                if not wrong:
                    small[small_name] = (tree, gives)
                faults.extend(wrong)
            except (ParseError, KeyError, IndexError, TypeError) as exc:  # L193-196: Whole()
                faults.append(f"{label}: {exc}")

    plans: dict[tuple[str, bool], dict[str, Any]] = {}
    # FloorPlan.cs L166-181: `plans` array.
    if not isinstance(root["plans"], list):
        raise ParseError("plans: array required")
    for item in root["plans"]:
        plan_obj = _require_obj(item, "plan")
        # FloorPlan.cs L168: skip plans for other styles or with null tree.
        if _require_text(plan_obj, "style") != style or plan_obj.get("tree") is None:
            if "tree" not in plan_obj:
                raise ParseError("tree: required")
            continue
        # FloorPlan.cs L169: room must be one of Rooms.All (throws outside Whole).
        room = _require_text(plan_obj, "room")
        if room not in ROOMS:
            raise ParseError(f"room: one of {', '.join(sorted(ROOMS))} required")
        # FloorPlan.cs L170: jumble must be boolean (throws outside Whole).
        if "jumble" not in plan_obj or not isinstance(plan_obj["jumble"], bool):
            raise ParseError("jumble: boolean required")
        jumble = plan_obj["jumble"]
        label = f"{style}, {room}{' with Jumble' if jumble else ''}"
        try:
            if strict_no_unread:
                allowed = {"style", "room", "jumble", "tree", "gives", "small"}
                if "third" in plan_obj:
                    allowed.add("third")
                _require_keys(plan_obj, label, allowed)
            tree = _parse_node(plan_obj["tree"])  # L173
            gives = _parse_steps(plan_obj["gives"])  # L173
            small_ref = _require_text(plan_obj, "small")  # L173
            third = _parse_opens(plan_obj["third"], strict_no_unread) if "third" in plan_obj else None  # L173
            wrong = _check_wrong(label, tree, gives, room, known_size)  # L174
            # FloorPlan.cs L175-176: `third` must name a Free(tree) leaf seat != band, valid side, share 1..99.
            if third is not None and (
                not any(leaf["seat"] == third["in"] for leaf in _free_leaves(tree))
                or third["in"] == "band"
                or third["side"] not in ("left", "right", "below")
                or not (1 <= third["share"] <= 99)
            ):
                wrong.append(
                    f"{label}: the third view cannot open {third['side']} in {third['in']} with {third['share']} of 100"
                )
            # FloorPlan.cs L177: `small` must exist in this file or `behind`.
            if small_ref not in small and (behind is None or small_ref not in behind["small"]):
                wrong.append(f"{label}: no small plan {small_ref}")
            # FloorPlan.cs L178: (room, jumble) must not appear twice.
            if not wrong:
                if (room, jumble) in plans:
                    wrong.append(f"{label} stands twice")
                else:
                    plans[(room, jumble)] = {
                        "style": style,
                        "room": room,
                        "jumble": jumble,
                        "tree": tree,
                        "gives": gives,
                        "small": small_ref,
                        "third": third,
                    }
            faults.extend(wrong)
        except (ParseError, KeyError, IndexError, TypeError) as exc:  # L193-196: Whole()
            faults.append(f"{label}: {exc}")

    return {"style": style, "shapes": shapes, "small": small, "plans": plans, "faults": faults}


def _run_tool(root: Path, *extra_args: str) -> subprocess.CompletedProcess[str]:
    cmd = [sys.executable, "-B", str(STYLE_PLANS_SCRIPT), "--root", str(root), *extra_args]
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")


def _stage_parts(tmp_root: Path, doc: dict[str, Any] | None = None) -> Path:
    parts_dst = tmp_root / "docs/progress/1.0/k2-style-parts.json"
    parts_dst.parent.mkdir(parents=True, exist_ok=True)
    if doc is None:
        parts_dst.write_bytes(PARTS_FILE.read_bytes())
    else:
        parts_dst.write_text(json.dumps(doc, indent=2), encoding="utf-8")
    return parts_dst


class StylePlansTests(unittest.TestCase):
    def test_six_files_equal_tool_output_and_are_deterministic(self) -> None:
        with tempfile.TemporaryDirectory() as tmp1, tempfile.TemporaryDirectory() as tmp2:
            r1, r2 = Path(tmp1), Path(tmp2)
            _stage_parts(r1)
            _stage_parts(r2)

            res1 = _run_tool(r1)
            self.assertEqual(res1.returncode, 0, res1.stdout + res1.stderr)
            res2 = _run_tool(r2)
            self.assertEqual(res2.returncode, 0, res2.stdout + res2.stderr)

            # `--check` passes against freshly generated output.
            chk = _run_tool(r1, "--check")
            self.assertEqual(chk.returncode, 0, chk.stdout + chk.stderr)

            for style in STYLES:
                b1 = (r1 / "tools/looklab/data/design/styles" / style / "plans.json").read_bytes()
                b2 = (r2 / "tools/looklab/data/design/styles" / style / "plans.json").read_bytes()
                committed = (OUTPUT_STYLES_DIR / style / "plans.json").read_bytes()
                self.assertEqual(b1, b2, f"{style}: non-deterministic output")
                self.assertEqual(committed, b1, f"{style}: output file differs from tool output")
                self.assertNotIn(b"\r", committed, f"{style}: CRLF line ending found")
                self.assertTrue(committed.endswith(b"\n") and not committed.endswith(b"\n\n"))

    def test_check_finds_changed_byte_and_writes_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _stage_parts(root)
            self.assertEqual(_run_tool(root).returncode, 0)

            # 1. Flip one byte in the middle of `paper/plans.json`.
            target = root / "tools/looklab/data/design/styles/paper/plans.json"
            original = target.read_bytes()
            lines = original.splitlines(keepends=True)
            line_idx = 10  # 1-based line 11
            flipped_line = lines[line_idx][:-2] + (b"X" if lines[line_idx][-2:-1] != b"X" else b"Y") + b"\n"
            mutated = b"".join(lines[:line_idx] + [flipped_line] + lines[line_idx + 1 :])
            self.assertEqual(len(mutated), len(original))
            target.write_bytes(mutated)

            chk = _run_tool(root, "--check")
            output = chk.stdout + chk.stderr
            self.assertNotEqual(chk.returncode, 0, "expected --check to fail on changed byte")
            self.assertIn("paper", output)
            self.assertIn(f"line {line_idx + 1}", output)
            self.assertEqual(target.read_bytes(), mutated, "--check must not modify files")

            # 2. Drop the final trailing newline byte in `graphite-bold/plans.json`.
            target.write_bytes(original)
            target2 = root / "tools/looklab/data/design/styles/graphite-bold/plans.json"
            orig2 = target2.read_bytes()
            last_line_no = len(orig2.splitlines(keepends=True))
            mutated2 = orig2[:-1]
            target2.write_bytes(mutated2)

            chk2 = _run_tool(root, "--check")
            output2 = chk2.stdout + chk2.stderr
            self.assertNotEqual(chk2.returncode, 0, "expected --check to fail on missing trailing newline")
            self.assertIn("graphite-bold", output2)
            self.assertIn(f"line {last_line_no}", output2)
            self.assertEqual(target2.read_bytes(), mutated2, "--check must not modify files")

    def test_planted_faults_are_refused_with_style_name(self) -> None:
        base_doc = json.loads(PARTS_FILE.read_text(encoding="utf-8"))
        if str(CHECKER_DIR) not in sys.path:
            sys.path.insert(0, str(CHECKER_DIR))
        import check_style_parts as csp

        def assert_refused(mutated_doc: dict[str, Any], expected_style: str, expected_phrase: str) -> None:
            expected_faults = csp.faults(mutated_doc)
            self.assertTrue(expected_faults, "planted fault was not caught by check_style_parts")
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                _stage_parts(root, mutated_doc)
                res = _run_tool(root)
                output = res.stdout + res.stderr
                self.assertNotEqual(res.returncode, 0, f"expected refusal for {expected_style}")
                self.assertIn(expected_style, output)
                self.assertIn(expected_phrase, output)
                # Ensure verbatim wording from check_style_parts.py appears and nothing was written.
                self.assertTrue(any(f in output for f in expected_faults), output)
                self.assertFalse((root / "tools/looklab/data/design/styles").exists())

        # Fault 1a: two parts in one place (`stops` and `dial` share a seat in `paper` Solve).
        doc_share = copy.deepcopy(base_doc)
        paper_solve = next(
            p for p in doc_share["plans"] if p["style"] == "paper" and p["room"] == "Solve" and not p["jumble"]
        )
        for leaf in csp.leaves(paper_solve["tree"]):
            if "stops" in leaf["parts"]:
                leaf["parts"].append("dial")
                break
        assert_refused(doc_share, "paper", "the slider of the preview and the dial of turns share")

        # Fault 1b: two parts in one place (same part `console` placed twice in `graphite` Solve).
        doc_dup = copy.deepcopy(base_doc)
        graphite_solve = next(
            p for p in doc_dup["plans"] if p["style"] == "graphite" and p["room"] == "Solve" and not p["jumble"]
        )
        for leaf in csp.leaves(graphite_solve["tree"]):
            if leaf["seat"] == "keys":
                leaf["parts"].append("console")
                break
        assert_refused(doc_dup, "graphite", "console stands twice")

        # Fault 2: a width below the least one (a view in `graphite` Solve narrows below 200px).
        doc_width = copy.deepcopy(base_doc)
        doc_width["shapes"]["views"]["row"] = [100, 128]
        small_tree = doc_width["small"]["graphite.solve"]["tree"]

        def shrink_views_share(node: dict[str, Any]) -> bool:
            if "row" in node:
                for entry in node["row"]:
                    if any(leaf["seat"] == "views" for leaf in csp.leaves(entry[1])):
                        diff = entry[0] - 10
                        entry[0] = 10
                        for sibling in node["row"]:
                            if sibling is not entry:
                                sibling[0] += diff
                                break
                        return True
                    if shrink_views_share(entry[1]):
                        return True
            elif "col" in node:
                for entry in node["col"]:
                    if shrink_views_share(entry[1]):
                        return True
            return False

        self.assertTrue(shrink_views_share(small_tree))
        assert_refused(doc_width, "graphite", "a view of ")

        # Fault 3: an unknown part in `paper-bold` Write.
        doc_unknown = copy.deepcopy(base_doc)
        pb_write = next(
            p for p in doc_unknown["plans"] if p["style"] == "paper-bold" and p["room"] == "Write"
        )
        csp.leaves(pb_write["tree"])[0]["parts"].append("radio")
        assert_refused(doc_unknown, "paper-bold", "radio is no part that has a seat")

    def test_floorplan_parse_accepts_all_six_files_with_no_unread_fields(self) -> None:
        plain_parsed = parse_plan_set(PLAIN_PLANS_FILE.read_text(encoding="utf-8"), strict_no_unread=True)
        self.assertEqual(plain_parsed["faults"], [])

        expected_plan_keys = {
            ("Solve", False),
            ("Solve", True),
            ("Write", False),
            ("Research", False),
            ("Review", False),
        }

        for style in STYLES:
            path = OUTPUT_STYLES_DIR / style / "plans.json"
            text = path.read_text(encoding="utf-8")
            # Parse both over `plain` (as FloorPlan.cs PlanSet.From does) and standalone (`behind=None`).
            for behind in (plain_parsed, None):
                parsed = parse_plan_set(text, behind=behind, strict_no_unread=True)
                self.assertEqual(parsed["style"], style)
                self.assertEqual(parsed["faults"], [], f"{style}: {parsed['faults']}")
                self.assertEqual(set(parsed["plans"].keys()), expected_plan_keys)
                expected_small = {f"{style}.solve", "jumble", "page"}
                if style == "graphite-bold":
                    expected_small.add("graphite-bold.focus")
                self.assertEqual(set(parsed["small"].keys()), expected_small)

    def test_python_reader_refuses_invalid_inputs_like_floorplan_cs(self) -> None:
        plain_text = PLAIN_PLANS_FILE.read_text(encoding="utf-8")
        plain_parsed = parse_plan_set(plain_text)

        # Top-level rejections (FloorPlan.cs L134-136).
        with self.assertRaises(ParseError):
            parse_plan_set('{"format":"wrong","version":1,"style":"x","plans":[]}')
        with self.assertRaises(ParseError):
            parse_plan_set('{"format":"magic600-style-plans","version":2,"style":"x","plans":[]}')
        with self.assertRaises(ParseError):
            parse_plan_set('{"format":"magic600-style-plans","version":1,"style":"x","plans":[],"extra":1}')

        # Plan-level faults collected by Whole() (FloorPlan.cs L173-178, L222-256).
        base = json.loads((OUTPUT_STYLES_DIR / "graphite/plans.json").read_text(encoding="utf-8"))

        # Unknown key inside a leaf (FloorPlan.cs L204).
        bad_leaf = copy.deepcopy(base)
        bad_leaf["plans"][0]["tree"]["col"][0][1]["drawn"] = [0, 0, 10, 10]
        self.assertTrue(parse_plan_set(json.dumps(bad_leaf), behind=plain_parsed)["faults"])

        # Unread key on plan (`beside`) refused by strict_no_unread.
        bad_unread = copy.deepcopy(base)
        bad_unread["plans"][0]["beside"] = {}
        self.assertTrue(parse_plan_set(json.dumps(bad_unread), behind=plain_parsed, strict_no_unread=True)["faults"])

        # Bad share sum != 100 (FloorPlan.cs L249).
        bad_share = copy.deepcopy(base)
        bad_share["plans"][0]["tree"]["col"][0][0] = 1
        self.assertTrue(
            any("not 100" in f for f in parse_plan_set(json.dumps(bad_share), behind=plain_parsed)["faults"])
        )

        # Unknown part (FloorPlan.cs L229).
        bad_part = copy.deepcopy(base)
        bad_part["plans"][0]["tree"]["col"][-1][1]["parts"].append("radio")
        self.assertTrue(
            any("radio is no part" in f for f in parse_plan_set(json.dumps(bad_part), behind=plain_parsed)["faults"])
        )

        # Invalid third share == 100 (FloorPlan.cs L175-176).
        bad_third = copy.deepcopy(base)
        bad_third["plans"][0]["third"]["share"] = 100
        self.assertTrue(
            any("third view" in f for f in parse_plan_set(json.dumps(bad_third), behind=plain_parsed)["faults"])
        )


if __name__ == "__main__":
    unittest.main()
