"""From the shell's raw dump to what a solver sees of the window: rows of text, whole or as changes.

A raw dump holds far more than the window shows, so a row is made only from the fields in SHOWN:

- `lines`: [group, text] for each text on screen, as the shell writes them today (ScreenText.cs);
- `states`: [line, word] for each control, where `line` counts from 0 in `lines` and `word` is one of STATES. The shell does
  not write this field yet.

Four more fields are read by the driver and never shown: `sample`, `window` (`foreground`, `size`), `services` (each service that
the program needs, by name, and whether it is there; not written yet) and `bound` (the digest and revision of the state on screen).

A row is [pane, text, state, ...]. A group is an inner name, and a panel's looks like a command id, so the solver gets it as plain
words. Standard library only.
"""
from __future__ import annotations

import json
import re
from difflib import SequenceMatcher

SHOWN = ("lines", "states")
STATES = ("enabled", "disabled", "selected", "focus")


def dumps(value: object) -> str:
    """The one way in which text for a solver is written. A text on the screen stays inside its quotation marks."""
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def pane(group: str) -> str:
    return re.sub(r"[\W_]+", " ", group).strip()


def problem(raw: dict, size: list[int]) -> str | None:
    """Why this dump ends the unit, or None. A field that is not there is as bad as a wrong one."""
    window, services = raw.get("window") or {}, raw.get("services") or {}
    if raw.get("sample") is not False:
        return "sample data"
    if not services or not all(there is True for there in services.values()) or any(name not in raw for name in SHOWN):
        return "missing service"
    if window.get("size") != size:
        return "wrong size"
    return None if window.get("foreground") is True else "lost focus"


def rows(raw: dict) -> list[list[str]]:
    found = [[pane(group), text] for group, text in raw["lines"]]
    for line, word in raw["states"]:
        if word not in STATES:
            raise ValueError(f"a control has the unknown state {word!r}")
        found[line].append(word)
    return found


def group(raw: dict, name: str, text: str | None = None) -> str | None:
    """The inner name of the pane `name`, if the window shows that pane, and that text in it."""
    return next((inner for inner, shown in raw["lines"] if pane(inner) == name and text in (None, shown)), None)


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
