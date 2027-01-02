#!/usr/bin/env python3
"""Check the plays of the styles: scenes, moves and what each event starts (docs/progress/1.0/k2-style-format.md, section 4).

The window reads the same files with Model/Style/PlayFile.cs, which refuses what this refuses; here it is known without a build, and for the
styles that have no style.json yet, whose moves.json and plays.json lie beside their scenes. The names of parts, points, moves and events are
those of k2-style-parts.json, plain/style.json and SolveEvents.cs.

  python tools/design/check_plays.py [--root <folder>]     all faults; exit 1 if there is one
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

STYLES = (
    "plain",
    "graphite",
    "paper",
    "graphite-expanded",
    "paper-expanded",
    "graphite-bold",
    "paper-bold",
)

REQUIRED_SCENES = (
    "commit",
    "back",
    "refused",
    "reward-piece",
    "reward-block",
    "reward-orbit",
    "reward-solve",
    "stage",
)

ROOT = Path(__file__).resolve().parents[2]
REWARD_EVENTS = frozenset({"PiecePlaced", "BlockJoined", "OrbitFinished", "ColoursRestored", "Solved"})
STYLES_DIR = "tools/looklab/data/design/styles"
PARTS_FILE = "docs/progress/1.0/k2-style-parts.json"
SYSTEM_FILE = "tools/looklab/data/design/system.json"
EVENTS_FILE = "tools/looklab/app/Chrome/Model/SolveEvents.cs"

PREVIEW_EVENTS = frozenset({"PreviewShown", "PreviewDropped", "PreviewStale"})

# Parts whose visual body is solely words or numbers (S7.1 / S7.6).
WORD_OR_NUMBER_PARTS = frozenset({
    "steps.facts",
    "bar.clock",
    "bar.changes",
    "bar.solve",
    "view.head",
    "view.foot",
    "view.legend",
    "el.number",
    "el.text",
    "keys",
    "console.line",
    "finish.log",
})

WORD_OR_NUMBER_POINTS = frozenset({
    ("el.mount", "title"),
})

# The one number that moves (S7.6): in a commit a counter turns its picture from the old number to the new one.
COUNTER_PARTS = frozenset({"steps.facts"})
COUNTER_MOVE = "strip.change"
MAX_COUNTER_MS = 300

VALID_SPREAD_ORDERS = frozenset({"left", "right", "in", "out", "stalk-to-tip", "order"})

MAX_PLAY_MS = 1400
MAX_BURST_MS = 900
MAX_CUES = 40
MAX_REWARD_MS = 2400
MAX_REWARD_ORBIT_FULL_MS = 5000
# The change into the showing scene is a change of room and no play; and the core's own movement of the puzzle has the limit of every move.
MAX_STAGE_MS = 1900
MAX_MOVE_MS = 5000
CUE_KEYS = frozenset({"at", "part", "point", "move", "ms", "for", "step", "to", "spread", "repeat", "burst"})


def load_spec(root: Path) -> dict[str, Any]:
    """Load the names of parts, points, moves, curves and events from the repository."""
    plain = json.loads((root / STYLES_DIR / "plain/style.json").read_text(encoding="utf-8"))
    parts_doc = json.loads((root / PARTS_FILE).read_text(encoding="utf-8"))
    cs_text = (root / EVENTS_FILE).read_text(encoding="utf-8")
    curves = frozenset(_find(json.loads((root / SYSTEM_FILE).read_text(encoding="utf-8")), "curves") or {})

    # Parse SolveKind enum values from SolveEvents.cs
    m = re.search(r"public\s+enum\s+SolveKind\s*\{(.*?)\}", cs_text, re.S)
    if not m:
        raise RuntimeError("Could not parse SolveKind enum from SolveEvents.cs")
    body = re.sub(r"//.*", "", m.group(1))
    events = frozenset(tok.strip() for tok in body.split(",") if tok.strip())

    known_moves: dict[str, dict[str, Any]] = dict(plain["moves"])
    known_parts: set[str] = set(plain["parts"].keys()) | {"stage"}

    # Build point matchers from k2-style-parts.json + S7.2 additions.
    point_specs: dict[str, list[str]] = {}
    for entry in parts_doc["parts"]:
        pid = entry["id"]
        if pid in known_parts:
            point_specs[pid] = list(entry.get("points") or [])

    # What S7.2 adds to the parts file. "edge" is the edge of a view that the move comes from.
    extras: dict[str, list[str]] = {
        "steps": ["step.0..6"],
        "global": ["edge"],
        "local": ["edge"],
        "tools": ["tool.0..11"],
    }
    for pid, pts in extras.items():
        point_specs[pid] = point_specs.get(pid, []) + pts
    # Every part has a middle, which also stands for a point that its form lacks.
    for pid in known_parts:
        point_specs[pid] = point_specs.get(pid, []) + ["centre"]

    return {
        "events": events,
        "moves": known_moves,
        "curves": curves,
        "parts": frozenset(known_parts),
        "points": point_specs,
    }


def _find(doc: Any, key: str) -> Any:
    """The first value of `key` at any depth."""
    if isinstance(doc, dict):
        if key in doc:
            return doc[key]
        for value in doc.values():
            if (found := _find(value, key)) is not None:
                return found
    return None


def is_valid_point(part: str, point: str, point_specs: dict[str, list[str]]) -> bool:
    """Return True if point is a valid named point of part."""
    if not isinstance(point, str) or not point:
        return False
    specs = point_specs.get(part)
    if not specs:
        return False
    for pattern in specs:
        if pattern == point:
            return True
        if m := re.fullmatch(r"(.+)\.0\.\.(\d+|n)", pattern):
            family, last = m.groups()
            # "cell" and "cell.n" are the one that the event is about.
            if point in (family, family + ".n"):
                return True
            number = point.removeprefix(family + ".")
            if number != point and re.fullmatch(r"\d+", number) and (last == "n" or int(number) <= int(last)):
                return True
    return False


def is_burst_cue(cue: dict[str, Any]) -> bool:
    """Particles and spray. A light that passes (`light.pass`) is none: it may run as long as its play."""
    return cue.get("burst") is True


def is_own_movement(cue: dict[str, Any]) -> bool:
    """The puzzle grows and goes back in the core, which has its own time."""
    return cue.get("move") == "part.grow" and cue.get("part") in ("global", "local") and cue.get("point") == "piece"


def is_word_or_number_target(part: str, point: str) -> bool:
    return part in WORD_OR_NUMBER_PARTS or (part, point) in WORD_OR_NUMBER_POINTS


def check_all(root: Path = ROOT, disabled_rules: frozenset[str] = frozenset()) -> list[str]:
    """Validate the styles under `root`. Returns a list of error strings."""
    spec = load_spec(root)
    out_dir = root / STYLES_DIR
    errors: list[str] = []

    def fail(rule: str, msg: str) -> None:
        if rule not in disabled_rules:
            errors.append(f"[{rule}] {msg}")

    handled_events: set[str] = set()

    for style in STYLES:
        sdir = out_dir / style
        if not sdir.is_dir():
            fail("missing_file", f"{style}: style directory is missing")
            continue

        # 1. The moves and the plays: of style.json where the style has one, else of the two files beside its scenes, which that one takes in.
        own = sdir / "style.json"
        beside = [sdir / f"{name}.json" for name in ("moves", "plays")]
        if own.is_file():
            for path in beside:
                if path.is_file():
                    fail("two_places", f"{style}: {path.name} stands beside style.json, which has the {path.stem} of a style")
            doc = _read(own, f"{style}/style.json", fail)
            blocks = [(f"{style}/style.json {name}", doc.get(name, {}) if isinstance(doc, dict) else {}) for name in ("moves", "plays")]
        else:
            blocks = [(f"{style}/{path.name}", _read(path, f"{style}/{path.name}", fail)) for path in beside]
        _check_moves(*blocks[0], spec, fail, own=style != "plain")
        _check_plays(*blocks[1], sdir, spec, fail, handled_events)

        # 3. Check required scenes exist and validate every scene file in scenes/
        scenes_dir = sdir / "scenes"
        if not scenes_dir.is_dir():
            fail("missing_file", f"{style}/scenes directory is missing")
            continue

        for req in REQUIRED_SCENES:
            req_path = scenes_dir / f"{req}.json"
            if not req_path.is_file():
                fail("missing_file", f"{style}/scenes/{req}.json is missing")

        scene_files = sorted(scenes_dir.glob("*.json"))
        for sf in scene_files:
            _check_scene(sf, style, spec, fail)

    # 4. Every SolveKind event must start something in at least one style.
    for ev in sorted(spec["events"]):
        if ev not in handled_events:
            fail("unhandled_event", f"event '{ev}' starts nothing in any style")

    return errors


def _read(path: Path, rel: str, fail) -> Any:
    if not path.is_file():
        fail("missing_file", f"{rel} is missing")
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail("invalid_json", f"{rel}: {exc}")
        return {}
    if not isinstance(data, dict):
        fail("invalid_json", f"{rel} must be a JSON object")
        return {}
    return data


def _check_moves(rel: str, moves: dict[str, Any], spec: dict[str, Any], fail, own: bool) -> None:
    for name, move in moves.items():
        if name not in spec["moves"]:
            fail("unknown_move", f"{rel}: unknown move '{name}'")
            continue
        # A style may give a part of a move, and the rest comes from the style that it falls back to.
        if not isinstance(move, dict) or not set(move) <= {"calm", "full", "ease", "still"}:
            fail("invalid_move", f"{rel}: '{name}' has calm, full, ease and still, and nothing else")
            continue
        for key in ("calm", "full"):
            if key in move and not (_whole(move[key]) and move[key] <= MAX_MOVE_MS):
                fail("invalid_move", f"{rel}: '{name}' {key} is a whole number of ms up to {MAX_MOVE_MS}")
        ease = move.get("ease", "linear")
        four = isinstance(ease, list) and len(ease) == 4 and all(isinstance(x, (int, float)) and 0 <= x <= 1 for x in ease)
        if not four and not (isinstance(ease, str) and ease in spec["curves"]):
            fail("invalid_move", f"{rel}: '{name}' ease {ease!r} is no curve of the design system and no four numbers from 0 to 1")
        if own and move == spec["moves"][name]:
            fail("redundant_move", f"{rel}: '{name}' does not differ from plain")


def _check_plays(rel: str, plays: dict[str, Any], sdir: Path, spec: dict[str, Any], fail, handled: set[str]) -> None:
    for ev, target in plays.items():
        if ev not in spec["events"]:
            fail("unknown_event", f"{rel}: unknown event '{ev}'")
            continue
        handled.add(ev)
        if isinstance(target, str):
            if ev in PREVIEW_EVENTS:
                fail("preview_runs_play", f"{rel}: preview event '{ev}' must not start a play '{target}'")
            if target == "scenes/stage.json":
                fail("stage_is_no_play", f"{rel}: '{ev}' starts the change into the showing scene, which is a change of room")
            if target.startswith("scenes/reward-") and ev not in REWARD_EVENTS:
                fail("reward_for_no_reward", f"{rel}: '{ev}' starts '{target}', and only what was earned has a reward's time")
            if not re.fullmatch(r"scenes/[a-z0-9_-]+\.json", target) or not (sdir / target).is_file():
                fail("missing_file", f"{rel}: '{ev}' points to missing '{target}'")
        elif isinstance(target, dict):
            part, point, move = target.get("part"), target.get("point"), target.get("move")
            if set(target) != {"part", "point", "move"}:
                fail("invalid_plays", f"{rel}:{ev}: one move has part, point and move")
            _check_place(f"{rel}:{ev}", part, point, spec, fail)
            if move not in spec["moves"]:
                fail("unknown_move", f"{rel}:{ev}: unknown move '{move}'")
        else:
            fail("invalid_plays", f"{rel}:{ev}: invalid target {target!r}")


def _check_place(loc: str, part: Any, point: Any, spec: dict[str, Any], fail, counts: bool = False) -> None:
    if part not in spec["parts"]:
        fail("unknown_part", f"{loc}: unknown part '{part}'")
    elif not is_valid_point(part, point, spec["points"]):
        fail("unknown_point", f"{loc}: unknown point '{point}' for part '{part}'")
    if not counts and is_word_or_number_target(part, point):
        fail("moves_word_or_number", f"{loc}: moves a word or a number ({part}.{point})")


def _whole(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _check_scene(
    scene_path: Path,
    style: str,
    spec: dict[str, Any],
    fail,
) -> None:
    rel = f"{style}/scenes/{scene_path.name}"
    try:
        data = json.loads(scene_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail("invalid_json", f"{rel}: {exc}")
        return

    if not isinstance(data, dict):
        fail("format_version", f"{rel}: root must be an object")
        return

    if data.get("format") != "magic600-style-play" or data.get("version") != 1:
        fail("format_version", f"{rel}: must declare format='magic600-style-play' and version=1")

    if "after" in data:
        if data["after"] not in spec["moves"]:
            fail("unknown_move", f"{rel}: unknown 'after' move '{data['after']}'")

    scene_stem = scene_path.stem
    is_reward = scene_stem.startswith("reward-")
    is_reward_orbit = scene_stem == "reward-orbit"

    for track_name in ("calm", "full"):
        cues = data.get(track_name)
        if not isinstance(cues, list):
            fail("format_version", f"{rel}: '{track_name}' must be a list")
            continue

        if len(cues) > MAX_CUES:
            fail("too_many_cues", f"{rel}:{track_name}: {len(cues)} cues exceeds limit {MAX_CUES}")

        for idx, cue in enumerate(cues):
            loc = f"{rel}:{track_name}[{idx}]"
            if not isinstance(cue, dict):
                fail("format_version", f"{loc}: cue must be an object")
                continue

            at = cue.get("at")
            ms = cue.get("ms")
            part = cue.get("part")
            point = cue.get("point")
            move = cue.get("move")
            for_events = cue.get("for")

            if not set(cue) <= CUE_KEYS:
                fail("format_version", f"{loc}: a cue has no {', '.join(sorted(set(cue) - CUE_KEYS))}")
            counts = (scene_stem == "commit" and part in COUNTER_PARTS and move == COUNTER_MOVE
                      and not {"to", "spread", "repeat", "burst"} & set(cue))
            _check_place(loc, part, point, spec, fail, counts)
            if counts and _whole(ms) and ms > MAX_COUNTER_MS:
                fail("counter_over_limit", f"{loc}: turns a counter for {ms} ms > {MAX_COUNTER_MS} ms (S7.6)")
            if move not in spec["moves"]:
                fail("unknown_move", f"{loc}: unknown move '{move}'")
            if scene_stem == "stage" and move != "room.change":
                fail("stage_is_no_play", f"{loc}: '{move}' in the change into the showing scene, which is a change of room")
            # The two steps of the end of a solve run one after the other, each with the time of a reward.
            if "step" in cue and not (scene_stem == "reward-solve" and cue["step"] in (1, 2) and _whole(cue["step"])):
                fail("invalid_addition", f"{loc}: 'step' is 1 or 2, and only reward-solve has steps")

            for key, value in (("at", at), ("ms", ms)):
                if not _whole(value):
                    fail("invalid_time", f"{loc}: '{key}' must be a non-negative integer")
            timed = _whole(at) and _whole(ms)
            if timed:
                end = at + ms
                if scene_stem == "stage":
                    if end > MAX_STAGE_MS:
                        fail("stage_over_limit", f"{loc}: ends at {end} ms > {MAX_STAGE_MS} ms")
                elif is_reward:
                    limit = MAX_MOVE_MS if is_own_movement(cue) or (is_reward_orbit and track_name == "full") else MAX_REWARD_MS
                    if end > limit:
                        fail("reward_over_limit", f"{loc}: reward cue ends at {end} ms > {limit} ms (S7.8)")
                else:
                    if end > MAX_PLAY_MS:
                        fail("over_1400", f"{loc}: cue ends at {end} ms > {MAX_PLAY_MS} ms (S7.1)")
                    if is_burst_cue(cue) and end > MAX_BURST_MS:
                        fail("burst_over_900", f"{loc}: burst cue ends at {end} ms > {MAX_BURST_MS} ms (S7.1)")

            # Events in 'for'
            if not isinstance(for_events, list):
                fail("unknown_event", f"{loc}: 'for' must be a list")
            else:
                for ev in for_events:
                    if ev not in spec["events"]:
                        fail("unknown_event", f"{loc}: unknown event '{ev}' in 'for'")

            # Optional additions: to, spread, repeat, burst
            if "to" in cue:
                to = cue["to"]
                if not isinstance(to, dict) or set(to) != {"part", "point"}:
                    fail("invalid_addition", f"{loc}: 'to' must be {{part, point}}")
                else:
                    _check_place(f"{loc} 'to'", to["part"], to["point"], spec, fail)

            if "spread" in cue:
                sp = cue["spread"]
                if not isinstance(sp, dict) or not set(sp) <= {"step", "order", "cap"}:
                    fail("invalid_addition", f"{loc}: 'spread' must be an object")
                else:
                    if not isinstance(sp.get("step"), int) or sp["step"] < 0:
                        fail("invalid_addition", f"{loc}: 'spread.step' must be int >= 0")
                    if sp.get("order") not in VALID_SPREAD_ORDERS:
                        fail("invalid_addition", f"{loc}: invalid 'spread.order' {sp.get('order')!r}")
                    if "cap" in sp and (not isinstance(sp["cap"], int) or sp["cap"] < 1):
                        fail("invalid_addition", f"{loc}: 'spread.cap' must be int >= 1")
                    elif timed and "cap" in sp and _whole(sp.get("step")) and (sp["cap"] - 1) * sp["step"] >= max(ms, 1):
                        fail("does_not_fit", f"{loc}: the last of {sp['cap']} begins after the cue's end")

            if "repeat" in cue:
                rp = cue["repeat"]
                if not isinstance(rp, dict) or not set(rp) <= {"count", "step"}:
                    fail("invalid_addition", f"{loc}: 'repeat' must be an object")
                else:
                    if not isinstance(rp.get("count"), int) or rp["count"] < 2:
                        fail("invalid_addition", f"{loc}: 'repeat.count' must be int >= 2")
                    if "step" in rp and (not isinstance(rp["step"], int) or rp["step"] < 0):
                        fail("invalid_addition", f"{loc}: 'repeat.step' must be int >= 0")
                    elif timed and _whole(rp.get("count")) and (rp["count"] - 1) * rp.get("step", 0) >= max(ms, 1):
                        fail("does_not_fit", f"{loc}: the last of {rp['count']} times begins after the cue's end")

            if "spread" in cue and "repeat" in cue:
                fail("invalid_addition", f"{loc}: has a 'spread' and a 'repeat'")

            if "burst" in cue and not isinstance(cue["burst"], bool):
                fail("invalid_addition", f"{loc}: 'burst' must be a boolean")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Check the plays of the styles.")
    parser.add_argument("--root", type=Path, default=ROOT, help="the repository, or a copy of the files that are read")
    args = parser.parse_args(argv)
    if errors := check_all(args.root):
        print("\n".join(errors), file=sys.stderr)
        print(f"{len(errors)} fault(s) in the plays of the styles.", file=sys.stderr)
        return 1
    print(f"The plays of {len(STYLES)} styles are in order.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
