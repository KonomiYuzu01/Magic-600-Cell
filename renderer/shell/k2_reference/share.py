"""Who solved the puzzle: the share of a whole solve that the solver's own scripts prepared.

The owner's bar is that at least 95% of a solve's factors were prepared by the solver's own scripts. A flat word does not say
into how many factors it divides (the shortest word with two readings has 52 turns), so nothing here counts factors in words.
What is counted is what a factor is for: pieces brought home. The reference restores 176,499 pieces by 88,352 factors, two
pieces a factor.

The steps are the commits on the branch that ends at the solved puzzle, in order. Each has its origin, which the caller has
proved from the journal, and the number of pieces that are not at home after it, which the caller has replayed on all
stickers. A stretch ends whenever fewer pieces are away than ever before; the pieces gained in it are the scripts' only if
every step of the stretch is a script's. So the shares always add up to the pieces of the start state: work that cancels,
work that is broken and repaired again and work on branches that were given up earn nothing for anybody.
"""
from __future__ import annotations

from typing import Iterable

SCRIPT, FORKED, HAND = "script", "forked", "hand"
"""A program of the solver's own; one that began as a copy of a built-in tool; everything else, and all that is not proved."""

HAND_AT_MOST = (1, 20)


def share(start: int, steps: Iterable[tuple[str, int]]) -> dict:
    """The verdict on one solve: `holds`, `fails` or `not solved`, with the pieces of each origin and every stretch by hand."""
    if type(start) is not int or start <= 0:
        raise ValueError(f"the start state needs a number of pieces that are away, not {start!r}")
    pieces = {SCRIPT: 0, FORKED: 0, HAND: 0}
    by_hand = []
    low, first, seen, away, count = start, 0, set(), start, 0
    for count, (origin, away) in enumerate(steps, 1):
        if origin not in pieces:
            raise ValueError(f"step {count}: {origin!r} is no origin")
        if type(away) is not int or away < 0:
            raise ValueError(f"step {count}: {away!r} is no number of pieces")
        seen.add(origin)
        if away < low:
            owner = next(kind for kind in (HAND, FORKED, SCRIPT) if kind in seen)
            pieces[owner] += low - away
            if owner == HAND:
                by_hand.append({"steps": [first + 1, count], "pieces": low - away, "with_scripts": len(seen) > 1})
            low, first, seen = away, count, set()
    part, whole = HAND_AT_MOST
    if away:
        verdict = "not solved"
    else:
        verdict = "holds" if whole * pieces[HAND] <= part * start else "fails"
    return {"verdict": verdict, "start": start, "commits": count, "pieces": pieces, "by_hand": by_hand}
