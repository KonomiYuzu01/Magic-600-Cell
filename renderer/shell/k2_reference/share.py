"""Whether the solver's own scripts prepared at least 95% of a whole solve's factors (docs/progress/1.0/k2-expert-units.md).

A flat word does not say into how many factors it divides, and pieces brought home do not say it either: one factor by hand
may bring three pieces home and the next one none. So nothing here is counted that could be read in two ways. Handwork is
bounded from above and the whole from below, each by a number that the solver cannot improve:

- The shortest factor has 24 turns, the shortest seed in the reference's table. A commit by hand with t turns therefore holds
  at most (t - 2) // 24 whole factors, and at each end a part of one more.
- A factor brings at most three pieces of its orbit home, so a start state with n pieces away needs at least n / 3 factors.

The answer is `holds` or `not provable`. It never says that a solve fails: a bound that is not met proves nothing.
"""
from __future__ import annotations

from typing import Iterable

SCRIPT, FORKED, HAND = "script", "forked", "hand"
"""A program of the solver's own; one that began as a copy of a built-in tool; everything else, and all that is not proved."""

SHORTEST_FACTOR = 24
PIECES_OF_A_FACTOR = 3
HAND_IN = 20
"""At most one factor in twenty by hand."""


def at_most(turns: int) -> int:
    """The most factors that a commit by hand can have a part in."""
    return turns if turns < 2 else (turns - 2) // SHORTEST_FACTOR + 2


def share(start: int, commits: Iterable[tuple[str, int]]) -> dict:
    """The verdict on every commit of a solve, those of given-up branches included.

    `start` is the number of pieces away in the start state, each commit its origin and its number of turns."""
    if type(start) is not int or start <= 0:
        raise ValueError(f"the start state needs a number of pieces that are away, not {start!r}")
    turns, count, by_hand = {SCRIPT: 0, FORKED: 0, HAND: 0}, {SCRIPT: 0, FORKED: 0, HAND: 0}, 0
    for number, (origin, length) in enumerate(commits, 1):
        if origin not in turns:
            raise ValueError(f"commit {number}: {origin!r} is no origin")
        if type(length) is not int or length < 0:
            raise ValueError(f"commit {number}: {length!r} is no number of turns")
        turns[origin] += length
        count[origin] += 1
        by_hand += at_most(length) if origin == HAND else 0
    needed = -(-start // PIECES_OF_A_FACTOR)
    return {
        "verdict": "holds" if HAND_IN * by_hand <= needed else "not provable",
        "by_hand_at_most": by_hand, "by_hand_allowed": needed // HAND_IN, "factors_at_least": needed,
        "turns": turns, "commits": count,
    }
