"""The level cards: what the prompt says that a solver of a level knows, in the program's own public words.

The cards are those of the Learn ladder (tools/looklab/data/learn/levels.json) and the words are the glossary's definitions
(docs/progress/1.0/glossary/terms.json). Which of them a level knows is ADR-D03's table (solve_test.PROFILES and GLOSSARY_LEVEL).
A `newcomer` has passed no lesson there, so the text is empty. A level that the tasks do not have is refused, and no card is
written here.

A card's command rows are left out, because their ids are not on the screen, and so are the glossary's rows that never reach the
interface. Standard library only.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]

import check  # noqa: E402
import solve_test  # noqa: E402


def plain(definition: str) -> str:
    """A definition without its link marks: [[Term]] and [[shown text|Term]] become the text that is shown."""
    return re.sub(r"\[\[([^\]|]+)(?:\|[^\]|]+)?\]\]", r"\1", definition)


def cards(level: str) -> str:
    if level not in check.LEVELS:
        raise LookupError(f"no task has the level {level!r}")
    known = solve_test.PROFILES[level]["passed"]
    if level == "newcomer" and not known:
        return ""
    levels, _ = solve_test.ladder()
    top = max(solve_test.GLOSSARY_LEVEL.get(name, "") for name in known)
    lines = [f"{levels[name]['name']}: {levels[name]['card']}" for name in known]
    lines += [f"{term['term']}: {plain(term['definition'])}" for term in solve_test.load_json(solve_test.GLOSSARY)["terms"]
              if term["level"] <= top and term.get("learner_facing") is not False]
    return "\n".join(lines)
