"""The level cards: what the prompt says that a solver of a level knows, in the program's own public words.

The cards are those of the Learn ladder (tools/looklab/data/learn/levels.json) and the words are the glossary's definitions
(docs/progress/1.0/glossary/terms.json). Which of them a level knows is ADR-D03's table (solve_test.PROFILES and GLOSSARY_LEVEL).
A `newcomer` has passed no lesson there, so the text is empty. A level that the tasks do not have is refused, and no card is
written here.

A card's command rows are left out, because their ids are not on the screen, and so are the glossary's rows that never reach the
interface. A researcher knows the whole glossary: the jumbling puzzle has no ladder of its own that would order its words.

A long unit gets, behind its level's cards, the method and the tools of its work (`known`, handover.md). In a packed folder the cards
stand written in `cards.json`, as they are here (pack.py): the table and the words come with the whole solve test. Standard library only.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import check  # noqa: E402

LAST = "L6"  # the glossary's highest level
WRITTEN = HERE / "cards.json"


def plain(definition: str) -> str:
    """A definition without its link marks: [[Term]] and [[shown text|Term]] become the text that is shown."""
    return re.sub(r"\[\[([^\]|]+)(?:\|[^\]|]+)?\]\]", r"\1", definition)


def cards(level: str) -> str:
    if level not in check.LEVELS:
        raise LookupError(f"no task has the level {level!r}")
    if WRITTEN.is_file():
        return check.load(WRITTEN)[level]
    import solve_test
    known = solve_test.PROFILES[level]["passed"]
    if level == "newcomer" and not known:
        return ""
    levels, _ = solve_test.ladder()
    top = LAST if level == "researcher" else max(solve_test.GLOSSARY_LEVEL.get(name, "") for name in known)
    lines = [f"{levels[name]['name']}: {levels[name]['card']}" for name in known]
    lines += [f"{term['term']}: {plain(term['definition'])}" for term in solve_test.load_json(solve_test.GLOSSARY)["terms"]
              if term["level"] <= top and term.get("learner_facing") is not False]
    return "\n".join(lines)


def known(task: dict) -> str:
    """All that stands behind "What you know" for `task`: its level's cards and, for a long unit, what the unit is handed over with."""
    said = cards(task["level"])
    if task["id"] not in check.LONG_IDS:
        return said
    return "\n".join((said, *check.handover(task["id"])))
