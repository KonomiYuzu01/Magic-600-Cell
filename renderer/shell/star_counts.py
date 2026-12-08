"""ADR-D03 E9: the star counts for Track B's estimate (ADR-D03.62).

Counts, orbit by orbit, the stars a whole solve of the base puzzle takes from a real scramble, under each of the two
targeting policies. It runs the retained 0.4 model (`core.py` on `assets/`) headless: the full profile, read only, and
no file of the model is written.

- The scramble is the package's own, `assets/demo_scramble.json`.
- The planner is `core.Planner.next`, as shipped. Every star it gives is applied with its full collateral, so an
  orbit is counted in the state the earlier orbits' stars left it.
- An orbit is solved after every orbit whose stars move its pieces (the seed atlas's collateral), the lowest id first.
- A policy names the Target. `buffers` follows the buffers' occupants: the Target is the home of the piece in Buffer
  A, or of the piece in Buffer B when A holds a buffer's own piece; when both do, the planner's own choice breaks the
  cycle. `id` takes Targets in position-id order, which is the planner's own choice every time.
- A count ends with the whole puzzle solved, which the run checks against the model's own state.

    python renderer/shell/star_counts.py              count, and compare with the table
    python renderer/shell/star_counts.py --write      count, and write the table
    python renderer/shell/star_counts.py --orbits 2   the first orbits of the order only (no table is written)

The table (`d03_estimate/star-counts.json`) is an estimate on sample data: counts of a method on a model, never a
measurement of the product, and no evidence of its speed. `solve_test.py`'s report reads it; nothing else does.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TABLE = HERE / "d03_estimate" / "star-counts.json"
FORMAT = "magic600-d03-star-counts/1"
LABEL = "estimate on sample data"
SCRAMBLE = "assets/demo_scramble.json"
POLICIES = {
    "buffers": "follow the buffers' occupants: the Target is the home of the piece in Buffer A, or in Buffer B when A "
               "holds a buffer's own piece; when both do, the lowest unfinished position breaks the cycle",
    "id": "take Targets in position-id order: the lowest unfinished position each time",
}
# What the planner calls each step, and the count it adds to.
INSERTION, TRANSFER = "position insertion", "orientation transfer"
COMMAND = "python renderer/shell/star_counts.py --write"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inputs() -> dict:
    """What the counts are counts of: the model, the scramble and the planner, by digest."""
    manifest = json.loads((ROOT / "assets" / "manifest.json").read_text(encoding="utf-8"))
    scramble = json.loads((ROOT / SCRAMBLE).read_text(encoding="utf-8"))
    return {"model_id": manifest["model_id"], "manifest_sha256": sha256(ROOT / "assets" / "manifest.json"),
            "scramble": SCRAMBLE, "scramble_sha256": sha256(ROOT / SCRAMBLE), "scramble_twists": len(scramble),
            "planner": "core.py, Planner.next", "core_sha256": sha256(ROOT / "core.py")}


class Live:
    """The fields of `core.PuzzleState` that the planner reads, kept up to date star by star."""

    def __init__(self, model):
        import numpy as np
        self.np, self.m = np, model
        self.labels = model.ids.copy()
        self.bad = np.zeros(model.np, np.int64)
        self.at, self.where = model.pids.copy(), model.pids.copy()
        self.position_correct = np.ones(model.np, bool)
        self.correct = np.ones(model.np, bool)
        self.orientation_wrong = np.zeros(model.np, bool)

    def apply(self, source, destination) -> None:
        np, m = self.np, self.m
        pieces = m.sp[destination]
        self.bad -= np.bincount(pieces, weights=self.labels[destination] != destination, minlength=m.np).astype(np.int64)
        self.labels[destination] = self.labels[source]
        self.bad += np.bincount(pieces, weights=self.labels[destination] != destination, minlength=m.np).astype(np.int64)
        moved = np.unique(pieces)
        self.at[moved] = m.sp[self.labels[m.first[moved]]]
        self.where[self.at[moved]] = moved
        self.position_correct[moved] = self.at[moved] == moved
        self.correct[moved] = self.bad[moved] == 0
        self.orientation_wrong[moved] = self.position_correct[moved] & ~self.correct[moved]


def order(model) -> list[int]:
    """The orbits in solving order: an orbit comes after every orbit whose stars move its pieces."""
    moved_by = {o: {p for p in range(35) if o in model.atlas[p]["collateral"]} for o in range(35)}
    done: list[int] = []
    while len(done) < 35:
        ready = [o for o in range(35) if o not in done and moved_by[o] <= set(done)]
        if not ready:
            raise ValueError("the seed atlas's collateral has a cycle: no solving order")
        done.append(ready[0])
    return done


def same(core, model, state: Live) -> bool:
    """The kept fields against the model's own reading of the same labels (which also validates the labels)."""
    np, truth = state.np, core.PuzzleState(model, state.labels)
    return all(np.array_equal(getattr(truth, name), getattr(state, name))
               for name in ("at", "where", "position_correct", "correct", "orientation_wrong"))


def scrambled(core, model) -> Live:
    state = Live(model)
    for twist in json.loads((ROOT / SCRAMBLE).read_text(encoding="utf-8")):
        state.apply(*model.move(int(twist)))
    if not same(core, model, state):
        raise ValueError("the kept state differs from the model's after the scramble")
    return state


def count_orbit(model, planner, state: Live, orbit: int, policy: str) -> dict:
    tree = model.trees[orbit]
    a, b = tree["buffers"]
    base = len(tree["seed"]) + 2 * len(tree["relocation"])
    row = {"stars": 0, "one_star": 0, "two_stars": 0, "wrong_frames": 0, "buffer_stars": 0, "primitives": 0, "longest": 0}
    while True:
        target = None
        if policy == "buffers":
            # The home of a buffer's occupant. It is unfinished, because its piece sits in the buffer.
            target = next((home for home in (int(state.at[a]), int(state.at[b])) if home not in (a, b)), None)
        stars, step = planner.next(state, orbit, target)
        if step["phase"] == "complete":
            return row
        for star in stars:
            state.apply(*model.star_net(star["orbit"], star["node"], star["sign"]))
            length = base + 2 * tree["depth"][star["node"]]
            row["primitives"] += length
            row["longest"] = max(row["longest"], length)
        if step["phase"] == INSERTION:
            row["stars"] += len(stars)
            row["one_star" if len(stars) == 1 else "two_stars"] += 1
        elif step["phase"] == TRANSFER:
            row["wrong_frames"] += 1
        else:
            row["buffer_stars"] += len(stars)


def load():
    """The retained model, as `core.py` loads and verifies it: its module and the model."""
    if str(ROOT) not in sys.path:
        sys.path.insert(0, str(ROOT))
    import core

    return core, core.Model()


def count(core, model, policy: str, limit: int | None = None, say=None) -> tuple[list[dict], dict]:
    """One whole solve under a policy (or its first `limit` orbits): a row per orbit, and what was checked."""
    import numpy as np

    planner = core.Planner(model)
    state = scrambled(core, model)
    moving = model.oid >= 0
    displaced = np.bincount(model.oid[moving], weights=~state.position_correct[moving], minlength=35).astype(int)
    facts = {"scrambled_state": core.state_hash(state.labels), "order": order(model), "solved": None}
    rows = []
    for orbit in facts["order"][:limit]:
        census, tree = model.census["orbits"][orbit], model.trees[orbit]
        row = {"orbit": orbit, "pieces": census["pieces"], "frames": census["orientation_order"],
               "displaced": int(displaced[orbit]), "base_star": len(tree["seed"]) + 2 * len(tree["relocation"]),
               **count_orbit(model, planner, state, orbit, policy)}
        if not same(core, model, state) or not bool(np.all(state.correct[model.oid == orbit])):
            raise ValueError(f"orbit {orbit} is not solved after its count")
        rows.append(row)
        if say:
            say(policy, row)
    if limit is None:
        facts["solved"] = bool(np.array_equal(state.labels, model.ids))
        if not facts["solved"]:
            raise ValueError("the puzzle is not solved after every orbit's count")
    return rows, facts


def table(limit: int | None = None, say=None) -> dict:
    core, model = load()
    counted = {policy: count(core, model, policy, limit, say) for policy in POLICIES}
    facts = counted["buffers"][1]
    if any(other[1] != facts for other in counted.values()):
        raise ValueError("the two counts did not start from one state and one order")
    shared = ("orbit", "pieces", "frames", "displaced", "base_star")
    orbits = []
    for at, first in enumerate(counted["buffers"][0]):
        row = {key: first[key] for key in shared}
        for policy in POLICIES:
            mine = counted[policy][0][at]
            if any(mine[key] != row[key] for key in shared):
                raise ValueError("the two counts disagree on an orbit's own facts")
            row[policy] = {key: value for key, value in mine.items() if key not in shared}
        orbits.append(row)
    keys = ("stars", "wrong_frames", "buffer_stars", "primitives")
    return {"format": FORMAT, "label": LABEL,
            "note": "Counts of the retained 0.4 model's own planner on the package's own scramble, every star applied "
                    "with its full collateral. A method on a model: never a measurement of the product. Per orbit and "
                    "policy: stars (the position insertions' stars; one_star and two_stars count the insertions), "
                    "wrong_frames (pieces at Home in a wrong frame, two stars each), buffer_stars (the stars that "
                    "turn the buffers' own pieces at the end), primitives (the twists of every star's word together) "
                    "and longest (the longest star word, in twists). base_star is the seed's word with its "
                    "relocation, in twists.",
            "command": COMMAND, "inputs": {**inputs(), "scrambled_state": facts["scrambled_state"]},
            "order": facts["order"], "solved": facts["solved"], "policies": POLICIES, "orbits": orbits,
            "totals": {"pieces": sum(row["pieces"] for row in orbits),
                       "displaced": sum(row["displaced"] for row in orbits),
                       # The sum of N(1 - 1/|G|): the wrong frames a scramble leaves on average (ADR-D03.62).
                       "expected_wrong_frames": round(sum(row["pieces"] * (1 - 1 / row["frames"]) for row in orbits)),
                       **{policy: {key: sum(row[policy][key] for row in orbits) for key in keys}
                          for policy in POLICIES}}}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--write", action="store_true", help="write the table")
    parser.add_argument("--orbits", type=int, default=None, help="count the first orbits of the order only")
    args = parser.parse_args(argv)
    if args.write and args.orbits is not None:
        parser.error("a table holds every orbit: --write takes no --orbits")
    doc = table(args.orbits, lambda policy, row: print(policy, json.dumps(row), flush=True))
    if args.orbits is not None:
        return 0
    text = json.dumps(doc, indent=1) + "\n"
    if args.write:
        TABLE.parent.mkdir(parents=True, exist_ok=True)
        TABLE.write_text(text, encoding="utf-8", newline="\n")
        print(f"written: {TABLE.relative_to(ROOT).as_posix()}")
        return 0
    if not TABLE.is_file() or TABLE.read_text(encoding="utf-8") != text:
        print("the table differs from this count: run with --write and review the difference")
        return 1
    print("the table is this count")
    return 0


if __name__ == "__main__":
    sys.exit(main())
