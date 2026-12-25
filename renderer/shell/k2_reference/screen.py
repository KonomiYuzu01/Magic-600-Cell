"""From the window's raw dump to what a solver sees of the window: rows of text, whole or as changes.

The dump (FORMAT) is the window adapter's evidence, and `fault` refuses one that is incomplete, inconsistent or not what the
manifest says. Its fields are those of DUMP, no more and no fewer:

- `version`: a number that rises whenever anything else in the dump changes.
- `panes`: the panes on screen, the topmost first. `label` is the title that a person reads, never an inner name (no `.`, `:` or `_`
  inside a word), and no two are the same. `box` is what the pane covers: left, top, right and bottom in the window's pixels.
- `rows`: the texts that are rendered and can be read now, each with the number of its pane. A text that is hidden, clipped,
  scrolled away or under a higher pane is no row, and a tooltip is one only while it is displayed, without a digest. `control`
  says whether it can be used. A control is `enabled` or `disabled`, and it may be `selected` and have the `focus`; a plain text
  has no state. `file` marks a name in the program's file list. `box` is the part that can be seen.
- `private`: what the driver checks and never shows. `settled`: the frame is finished. `sample`: sample mode is on. `foreground`:
  the window has the system's focus. `size`: the window's. `services`: each service by name, and whether it works. `session`: the
  identity of the open session. `bound`: digest and revision of the state on screen. `made`: the names of the files that were
  made in the unit's folder since its start. `fields`: every field for text on screen, with its row, its whole value, the
  selection in it, and its kind: `open` names a file to read, `save` a file to write, `text` is any other.

A solver gets a row as [label, text, state, ...] and nothing else of all this. Standard library only.
"""
from __future__ import annotations

import json
import re
from difflib import SequenceMatcher

FORMAT = "m600-k2-dump/1"
STATES = {"enabled", "disabled", "selected", "focus"}
BOUND = {"digest": str, "revision": int}
DUMP = {
    "format": {FORMAT}, "version": int, "panes": [{"label": str, "box": [int]}],
    "rows": [{"pane": int, "text": str, "control": bool, "states": [STATES], "file": bool, "box": [int]}],
    "private": {"settled": bool, "sample": bool, "foreground": bool, "size": [int], "services": dict, "session": str,
                "bound": BOUND, "made": [str],
                "fields": [{"row": int, "kind": {"text", "open", "save"}, "value": str, "start": int, "end": int}]}}


def dumps(value: object) -> str:
    """The one way in which text for a solver is written. A text on the screen stays inside its quotation marks."""
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def unlike(value: object, shape: object, at: str) -> str | None:
    """Where `value` first leaves `shape`, or None. A shape is a type, a set of words, a list with the shape of every item, a
    dict with exactly the fields, or a tuple of shapes of which one has to fit."""
    if isinstance(shape, tuple):
        return None if any(unlike(value, one, at) is None for one in shape) else at
    if isinstance(shape, set):
        return None if type(value) is str and value in shape else at
    if isinstance(shape, dict):
        if type(value) is not dict or set(value) != set(shape):
            return at
        parts = [(value[name], one, f"{at}.{name}") for name, one in shape.items()]
    elif isinstance(shape, list):
        if type(value) is not list:
            return at
        parts = [(one, shape[0], f"{at}[{number}]") for number, one in enumerate(value)]
    else:
        return None if type(value) is shape else at
    return next((found for part in parts if (found := unlike(*part))), None)


def bad_bound(bound: dict) -> bool:
    return not re.fullmatch(r"[0-9a-f]{64}", bound["digest"]) or bound["revision"] < 0


def inside(box: list[int], outer: list[int]) -> bool:
    return (len(box) == 4 and outer[0] <= box[0] < box[2] <= outer[2] and outer[1] <= box[1] < box[3] <= outer[3])


def apart(one: list[int], other: list[int]) -> bool:
    return one[2] <= other[0] or other[2] <= one[0] or one[3] <= other[1] or other[3] <= one[1]


def torn(raw: dict) -> str | None:
    """What does not fit together in a dump that has the right form, or None."""
    panes, rows, private = raw["panes"], raw["rows"], raw["private"]
    boxes, labels = [pane["box"] for pane in panes], [pane["label"].strip() for pane in panes]
    if not private["settled"] or not rows:
        return "the frame is not finished"
    if bad_bound(private["bound"]):
        return "the state on screen has no digest or revision"
    if not all(labels) or len(set(labels)) < len(labels):
        return "two panes have the same label, or one has none"
    if not all(inside(box, [0, 0, *private["size"]]) for box in boxes):
        return "a pane is not in the window"
    for number, row in enumerate(rows):
        if not 0 <= row["pane"] < len(panes):
            return f"row {number} has no pane"
        if not inside(row["box"], boxes[row["pane"]]) or not all(apart(row["box"], box) for box in boxes[:row["pane"]]):
            return f"row {number} cannot be seen"
        states = set(row["states"])
        if len(states) < len(row["states"]) or len(states & {"enabled", "disabled"}) != row["control"] or states and not row["control"]:
            return f"row {number} has not the states of what it is"
    if sum("focus" in row["states"] for row in rows) > 1:
        return "two rows have the focus"
    seen = set()
    for field in private["fields"]:
        if not 0 <= field["row"] < len(rows) or not rows[field["row"]]["control"] or field["row"] in seen:
            return "a field has no row of its own"
        if not 0 <= field["start"] <= field["end"] <= len(field["value"]):
            return "a field's selection is not in it"
        seen.add(field["row"])
    return None


def fault(raw: object, manifest: dict) -> tuple[str, str] | None:
    """Why this dump ends the unit, as a reason of driver.REASONS and a note, or None."""
    where = unlike(raw, DUMP, "dump")
    if where:
        return "incomplete evidence", f"{where} is missing or has another form"
    private = raw["private"]
    if private["sample"]:
        return "sample data", ""
    if private["session"] != manifest["identity"]["session"]:
        return "wrong identity", "another session is open"
    gone = [name for name in manifest["services"] if private["services"].get(name) is not True]
    if gone:
        return "missing service", ", ".join(gone)
    if private["size"] != manifest["size"]:
        return "wrong size", str(private["size"])
    if not private["foreground"]:
        return "lost focus", ""
    why = torn(raw)
    if why:
        return "incomplete evidence", why
    foreign = [row["text"] for row in raw["rows"] if row["file"] and row["text"] not in files(raw, manifest)]
    return ("lost isolation", f"the program lists files that are not the unit's: {foreign}") if foreign else None


def files(raw: dict, manifest: dict) -> set[str]:
    """The files that the unit may name: those of its start state, and those made in it."""
    return {*manifest["files"], *raw["private"]["made"]}


def rows(raw: dict) -> list[list[str]]:
    return [[raw["panes"][row["pane"]]["label"], row["text"], *row["states"]] for row in raw["rows"]]


def changes(before: list, after: list) -> list:
    """[at, gone, rows] for each place that differs; `at` counts in `before`."""
    matcher = SequenceMatcher(None, [dumps(row) for row in before], [dumps(row) for row in after], autojunk=False)
    return [[at, end - at, after[start:stop]] for kind, at, end, start, stop in matcher.get_opcodes() if kind != "equal"]


def rebuilt(before: list, changed: list) -> list:
    """The whole screen again, from the one before and its changes."""
    found = list(before)
    for at, gone, new in reversed(changed):
        found[at:at + gone] = new
    return found


def observation(before: list | None, after: list) -> dict:
    """The screen as a solver gets it: the changes since `before` if they are shorter, else the whole of it."""
    whole = {"screen": after}
    if before is None:
        return whole
    return min({"changes": changes(before, after)}, whole, key=lambda one: len(dumps(one)))
