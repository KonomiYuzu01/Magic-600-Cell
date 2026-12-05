"""Nexus cards (owner, 1 December 2026): made in the reduced round from the images the owner
liked there, kept in the private data folder (cards.json), never put into the product.

    python tools/tastelab/cards.py [--data DIR]       # rewrite reports/k2-nexus-cards.md

A card is one image, what interests the owner in it (one line), a bridge to the 600-cell
and a place where it could show, with an optional note. Bridges and places are the
references page's (refs/model.js; tests/test_tastelab_cards.py keeps them equal). The K2
brief carries the owner's card text; for a class A image also its public credit, for a
class B image nothing but the owner's words. Ratings are not in the brief.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

if not __package__:
    sys.path[0] = str(Path(__file__).resolve().parents[1])

from tastelab import common, rounds

KIND = "tastelab-nexus-cards"
VERSION = 1
INTEREST_MAX = 120
BRIDGES = ("symmetry", "quaternions", "hopf-fibres", "stage-order", "instrument", "other")
BRIDGE_LABELS = {"symmetry": "Symmetry", "quaternions": "Quaternions", "hopf-fibres": "Hopf fibres",
                 "stage-order": "Stage order", "instrument": "Instrument metaphor", "other": "Other"}
PLACES = ("theme", "signature-moment", "theory-figure", "icon-motif", "celebration", "other")
PLACE_LABELS = {"theme": "Theme", "signature-moment": "Signature moment", "theory-figure": "Theory-book figure",
                "icon-motif": "Icon motif", "celebration": "Celebration", "other": "Other"}
# Tabs and line breaks become spaces; other control characters are refused.
_CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")


@dataclass(frozen=True)
class Card:
    sha256: str
    interest: str
    bridge: str
    place: str
    note: str
    updated: str


def cards_path(root) -> Path:
    return Path(root) / "cards.json"


def brief_path(root) -> Path:
    return Path(root) / "reports" / "k2-nexus-cards.md"


def clean(text) -> str:
    return " ".join(str(text).split())


def make(sha256, interest, bridge, place, note="", updated=None) -> Card:
    """A checked card; raises ValueError with the reason."""
    if not common.valid_sha(sha256):
        raise ValueError("unknown image")
    if any(_CONTROL.search(str(v)) for v in (interest, note)):
        raise ValueError("control characters are not allowed")
    interest, note = clean(interest), clean(note)
    if not interest:
        raise ValueError("write what interests you in this image")
    if len(interest) > INTEREST_MAX:
        raise ValueError(f"the interest line has at most {INTEREST_MAX} characters")
    if len(note) > common.NOTE_MAX:
        raise ValueError(f"the note has at most {common.NOTE_MAX} characters")
    if bridge not in BRIDGES:
        raise ValueError("choose a bridge")
    if place not in PLACES:
        raise ValueError("choose a place")
    return Card(sha256, interest, bridge, place, note, updated or common.now_iso())


def load(root) -> dict[str, Card]:
    """sha256 -> card, in the order the cards were first made."""
    path = common.check_input(cards_path(root), kind="cards file")
    if not path.exists():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict) or set(data) != {"kind", "version", "cards"} or data["kind"] != KIND \
                or data["version"] != VERSION or not isinstance(data["cards"], list):
            raise ValueError("not a cards file of this version")
        out = {}
        for item in data["cards"]:
            if not isinstance(item, dict) or set(item) != {"sha256", "interest", "bridge", "place", "note", "updated"}:
                raise ValueError("a card has unexpected fields")
            card = make(item["sha256"], item["interest"], item["bridge"], item["place"], item["note"], item["updated"])
            if card.sha256 in out:
                raise ValueError("two cards for one image")
            out[card.sha256] = card
        return out
    except (OSError, ValueError, TypeError) as exc:
        raise common.Refused(f"cards file: {exc}") from None


def save(root, cards: dict[str, Card]) -> Path:
    data = {"kind": KIND, "version": VERSION, "cards": [card.__dict__ for card in cards.values()]}
    path = cards_path(root)
    rounds.write_text(path, json.dumps(data, ensure_ascii=False, indent=1) + "\n")
    return path


def brief(store, cards: dict[str, Card], *, day=None) -> str:
    """The K2 art brief: the owner's card text, and the public credit of class A images only."""
    lines = ["# Taste Lab reduced round: Nexus cards for K2", "",
             f"Written {day or common.local_day()} from the owner's private Taste Lab library. The owner made these "
             "cards from images they liked in the reduced round. Nexus cards stay out of the product (owner, "
             "1 December 2026); they inform K2's art script. Class B images are private references: only the "
             "owner's words about them are given.", ""]
    if not cards:
        lines.append("No cards yet.")
    for number, card in enumerate(cards.values(), 1):
        meta = store.image(card.sha256)
        lines.append(f"{number}. \"{card.interest}\" (bridge: {BRIDGE_LABELS[card.bridge]}; place: "
                     f"{PLACE_LABELS[card.place]})")
        if meta is not None and meta.tier == "A":
            credit = "; ".join(part for part in (f"\"{clean(meta.title)}\"" if meta.title else "",
                                                 clean(meta.attribution), meta.source, meta.licence,
                                                 meta.page_url or "") if part)
            lines.append(f"   - Image (class A): {credit}")
        elif meta is not None:
            lines.append("   - Image: a class B private reference, not described here.")
        else:
            lines.append("   - Image: removed from the library since the card was made.")
        if card.note:
            lines.append(f"   - Owner's note: \"{card.note}\"")
    return "\n".join(lines) + "\n"


def write_brief(store, root, cards: dict[str, Card]) -> Path:
    path = brief_path(root)
    rounds.write_text(path, brief(store, cards))
    return path


def main(argv=None) -> int:
    from tastelab import store

    parser = argparse.ArgumentParser(description="Rewrite the K2 brief of the Nexus cards (local only)")
    parser.add_argument("--data", metavar="DIR", help="private Taste Lab data folder")
    args = parser.parse_args(argv)
    try:
        root = common.data_root(args.data)
        with store.Store(root) as db:
            path = write_brief(db, root, load(root))
    except common.Refused as exc:
        print("cards: " + " ".join(str(exc).splitlines()), file=sys.stderr)
        return 2
    print(f"K2 brief: {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
