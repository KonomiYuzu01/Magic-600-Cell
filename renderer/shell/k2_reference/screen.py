"""From the window's raw dump to what a solver sees of the window: rows of text, whole or as changes.

The dump (FORMAT) is the window adapter's evidence, and `fault` refuses one that is incomplete, inconsistent or not what the
manifest says. Its fields are those of DUMP, no more and no fewer. All boxes are left, top, right and bottom in the window's
pixels, and half open: the right and the bottom edge are outside.

- `version`: a number that rises whenever anything else in the dump changes, except what runs by itself: the text and the box of a
  row that is no control, such as a clock, and the place in the journal.
- `panes`: the panes on screen, the topmost first, with what each covers. `label` is the title that a person reads, never an
  inner name (no `.`, `:` or `_` inside a word), and no two are the same. A pane with a document has its kind and number as label
  ("Script 2"; no number is given twice in a unit) and the bare name of its file, or None, as `document`; elsewhere that is
  None. `public` puts the name behind the label if the solver may know it.
- `rows`: the texts that are rendered and can be read now, in reading order: from top to bottom, then from left to right. Each
  has the number of its pane, and `box` is the part that can be seen. A text that is hidden, clipped, scrolled away or under a
  higher pane is no row, and a tooltip is one only while it is displayed, without a digest. `role` is `text` for what cannot be
  used, `field` for every control that takes text (its `text` is the part of its value that can be read), `file` for a name in
  the program's list of files, `button` for what does something at once, a menu's entry too, and `item` for any other control. A
  control is `enabled` or `disabled`, and it may be `selected` and have the `focus`; a `text` has no state. Controls with equal
  texts stay as they are: `public` numbers them.
- `private`: what the driver checks and never shows. `settled`: the frame is finished. `sample`: sample mode is on. `foreground`:
  the window has the system's focus. `size`: the window's. `services`: each service by name, and whether it works. `session`: the
  id of the session that the program was started on; a practice copy or a research session that is opened in it changes nothing
  here. `practice`: None, or the id of the practice copy that was opened last and `history`, the number of entries that its move
  history held right after its opening was confirmed, read from that session. `state`: digest and revision of the state on
  screen. `journal`: the position up to which the screen shows the durable journal, which is one for all sessions of the
  folder: the number of its records and the digest of the last one, or of no bytes if there is none. `clipboard`: its text.
  `fields`: one entry for each row that is a `field`: the row's number, the whole value, the selection in it, and its kind.
  `document` is an editor with lines, `open` names a file to read, `save` one to write, `text` is any other.

A solver gets a row as [label, text, state, ...] and nothing else of all this. Standard library only.
"""
from __future__ import annotations

import json
import re
from difflib import SequenceMatcher

FORMAT = "m600-k2-dump/2"
ROLES = {"text", "item", "button", "file", "field"}
STATES = {"enabled", "disabled", "selected", "focus"}
NONE = type(None)
MARK = {"digest": str, "revision": int}
POSITION = {"digest": str, "count": int}
DUMP = {
    "format": {FORMAT}, "version": int, "panes": [{"label": str, "document": (str, NONE), "box": [int]}],
    "rows": [{"pane": int, "role": ROLES, "text": str, "states": [STATES], "box": [int]}],
    "private": {"settled": bool, "sample": bool, "foreground": bool, "size": [int], "services": dict, "session": str,
                "practice": ({"session": str, "history": int}, NONE), "state": MARK, "journal": POSITION, "clipboard": str,
                "fields": [{"row": int, "kind": {"text", "document", "open", "save"}, "value": str, "start": int, "end": int}]}}
INNER = re.compile(r"\w[.:_]\w")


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


def bad(mark: dict) -> bool:
    """Whether a MARK or a POSITION says nothing."""
    return not re.fullmatch(r"[0-9a-f]{64}", mark["digest"]) or min(mark.get("revision", 0), mark.get("count", 0)) < 0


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
    if bad(private["state"]) or bad(private["journal"]):
        return "the state on screen or its place in the journal is not known"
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
        if len(states) < len(row["states"]) or len(states & {"enabled", "disabled"}) != (row["role"] != "text") or \
                states and row["role"] == "text":
            return f"row {number} has not the states of what it is"
    if sum("focus" in row["states"] for row in rows) > 1:
        return "two rows have the focus"
    if sorted(field["row"] for field in private["fields"]) != [number for number, row in enumerate(rows) if row["role"] == "field"]:
        return "not every field has one entry, or an entry has no field"
    if not all(0 <= field["start"] <= field["end"] <= len(field["value"]) for field in private["fields"]):
        return "a field's selection is not in it"
    return None


def fault(raw: object, manifest: dict) -> tuple[str, str] | None:
    """Why this dump ends the unit, as a reason of driver.REASONS and a note, or None. What stops the run counts also in a dump
    that is not whole."""
    private = raw.get("private") if isinstance(raw, dict) else None
    private = private if isinstance(private, dict) else {}
    if private.get("sample") is True:
        return "sample data", ""
    if isinstance(private.get("session"), str) and private["session"] != manifest["identity"]["session"]:
        return "wrong identity", "another session is open"
    if isinstance(private.get("services"), dict):
        gone = [name for name in manifest["services"] if private["services"].get(name) is not True]
        if gone:
            return "missing service", ", ".join(gone)
    where = unlike(raw, DUMP, "dump")
    if where:
        return "incomplete evidence", f"{where} is missing or has another form"
    if private["size"] != manifest["size"]:
        return "wrong size", str(private["size"])
    if not private["foreground"]:
        return "lost focus", ""
    why = torn(raw)
    if why:
        return "incomplete evidence", why
    if any(INNER.search(pane["label"]) for pane in raw["panes"]):
        return "leaked private data", "a pane's label is an inner name"
    return None


def public(raw: dict, files: set[str]) -> dict:
    """The dump under the names that a solver knows; `files` are the names of files that it may know. `panes` has the box of each
    label, the topmost first. A row has its pane's label, and of controls with the same text in one pane each gets its number,
    so a row says all of what a control is. `fields` and `clipboard` stay with the driver; a field has a `name` that it keeps."""
    labels = [pane["label"] + (f" ({pane['document']})" if pane["document"] in files else "") for pane in raw["panes"]]
    rows = [row | {"pane": labels[row["pane"]]} for row in raw["rows"]]
    same: dict[tuple, list[dict]] = {}
    for row in rows:
        if row["role"] != "text":
            same.setdefault((row["pane"], row["text"]), []).append(row)
    for alike in same.values():
        for number, row in enumerate(alike if len(alike) > 1 else [], 1):
            row["text"] = f"{row['text']} ({number} of {len(alike)})".lstrip()
    fields: list[dict] = []
    for field in sorted(raw["private"]["fields"], key=lambda one: one["row"]):
        label = raw["panes"][raw["rows"][field["row"]]["pane"]]["label"]
        fields.append(field | {"name": (label, sum(one["name"][0] == label for one in fields))})
    return {"version": raw["version"], "panes": dict(zip(labels, (pane["box"] for pane in raw["panes"]))), "rows": rows,
            "fields": fields, "clipboard": raw["private"]["clipboard"]}


def rows(shown: dict) -> list[list[str]]:
    """What a solver gets of a `public` dump."""
    return [[row["pane"], row["text"], *row["states"]] for row in shown["rows"]]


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
