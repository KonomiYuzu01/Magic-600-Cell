"""The reduced round (owner, 1 December 2026; docs/progress/1.0/taste-lab-reduced-plan.md).

    python tools/tastelab/rounds.py [--data DIR]       # print the round's progress

About 250 class A and 250 class B images of the library, chosen once, for one bounded
rating round in the rating window (`rate.py --round`):
- class A: the image nearest the centre of each of 250 k-means clusters fitted on class
  A embeddings only;
- class B never enters a fit or reads an embedding (TLPLAN-02): it is sampled evenly over
  its (source, search term) groups with a fixed seed.
The two lists alternate in a seeded order. The round file (rounds/reduced.json in the
private data folder) keeps the members, their order and the last rating id when the round
began. An image's result in the round is its latest rating after that id that was not
undone. Nothing leaves the data folder.
"""
from __future__ import annotations

import argparse
import json
import os
import secrets
import sys
from dataclasses import dataclass
from pathlib import Path

if not __package__:
    sys.path[0] = str(Path(__file__).resolve().parents[1])

from tastelab import common

NAME = "reduced"
KIND = "tastelab-round"
VERSION = 1
PER_TIER = 250
SEED = 20261201


@dataclass(frozen=True)
class Member:
    sha256: str
    tier: str


@dataclass(frozen=True)
class Round:
    name: str
    created: str
    seed: int
    per_tier: int
    after_rating: int
    members: tuple[Member, ...]


def round_path(root) -> Path:
    return Path(root) / "rounds" / f"{NAME}.json"


def _eligible(store, image) -> bool:
    return store.has_image(image.sha256) and not store.is_blocked(image.sha256)


def pick_class_a(store, model_id: str, n: int = PER_TIER, seed: int = SEED) -> list[str]:
    """The class A image nearest each k-means centre, largest cluster first; every image when there are at most n."""
    import numpy as np
    from tastelab import embed, learn

    candidates = sorted(m.sha256 for m in store.images(tier="A") if _eligible(store, m))
    blobs = store.embeddings(model_id, candidates)
    shas = [sha for sha in candidates if sha in blobs]
    if len(shas) <= n:
        return shas
    X = embed.normalise(learn._vectors(blobs[sha] for sha in shas))
    clusters = learn.KMeans(n_clusters=n, n_init=1, random_state=seed).fit(X)
    distances = clusters.transform(X)
    labels = clusters.labels_
    sizes = np.bincount(labels, minlength=n)
    picks = []
    for cluster in np.argsort(-sizes, kind="stable"):
        members = np.flatnonzero(labels == cluster)
        if members.size:
            picks.append(shas[int(members[np.argmin(distances[members, cluster])])])
    return picks


def pick_class_b(store, n: int = PER_TIER, seed: int = SEED) -> list[str]:
    """Class B sampled evenly over its (source, search term) groups; no embedding is read and nothing is fitted."""
    import numpy as np

    groups = {}
    for m in store.images(tier="B"):
        if _eligible(store, m):
            groups.setdefault((m.source, m.query or ""), []).append(m.sha256)
    rng = np.random.default_rng(seed)
    queues = [list(rng.permutation(sorted(groups[key]))) for key in sorted(groups)]
    picks = []
    while len(picks) < n and any(queues):
        for queue in queues:
            if queue and len(picks) < n:
                picks.append(str(queue.pop(0)))
    return picks


def build(store, model_id: str, *, n: int = PER_TIER, seed: int = SEED) -> Round:
    import numpy as np

    a = pick_class_a(store, model_id, n, seed)
    b = pick_class_b(store, n, seed)
    rng = np.random.default_rng(seed)
    a = [a[i] for i in rng.permutation(len(a))]
    b = [b[i] for i in rng.permutation(len(b))]
    members = []
    for i in range(max(len(a), len(b))):
        members.extend(Member(sha, tier) for sha, tier in ((a[i] if i < len(a) else None, "A"),
                                                           (b[i] if i < len(b) else None, "B")) if sha)
    return Round(NAME, common.now_iso(), seed, n, store.last_rating_id(), tuple(members))


def to_json(rnd: Round) -> dict:
    return {"kind": KIND, "version": VERSION, "name": rnd.name, "created": rnd.created, "seed": rnd.seed,
            "per_tier": rnd.per_tier, "after_rating": rnd.after_rating,
            "members": [{"sha256": m.sha256, "tier": m.tier} for m in rnd.members]}


def from_json(data) -> Round:
    def refuse(why):
        raise common.Refused(f"round file: {why}")

    keys = {"kind", "version", "name", "created", "seed", "per_tier", "after_rating", "members"}
    if not isinstance(data, dict) or set(data) != keys:
        refuse("unexpected fields")
    if data["kind"] != KIND or data["version"] != VERSION or data["name"] != NAME:
        refuse("not a reduced round of this version")
    for key in ("seed", "per_tier", "after_rating"):
        if type(data[key]) is not int or data[key] < 0:
            refuse(f"{key} must be a whole number")
    if not isinstance(data["created"], str) or not isinstance(data["members"], list):
        refuse("created or members has the wrong type")
    members, seen = [], set()
    for item in data["members"]:
        if not isinstance(item, dict) or set(item) != {"sha256", "tier"}:
            refuse("a member has unexpected fields")
        if not common.valid_sha(item["sha256"]) or item["tier"] not in common.TIERS or item["sha256"] in seen:
            refuse("a member is not a unique image of tier A or B")
        seen.add(item["sha256"])
        members.append(Member(item["sha256"], item["tier"]))
    for tier in common.TIERS:
        if sum(m.tier == tier for m in members) > data["per_tier"]:
            refuse(f"more than per_tier members of tier {tier}")
    return Round(data["name"], data["created"], data["seed"], data["per_tier"], data["after_rating"], tuple(members))


def write_text(path: Path, text: str) -> None:
    """Replace a private file atomically: a fresh temporary name in the same folder, then os.replace."""
    path = common.check_input(path, kind="private file")
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(f".{path.name}.{secrets.token_hex(4)}.tmp")
    try:
        with temporary.open("x", encoding="utf-8", newline="\n") as fh:
            fh.write(text)
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)


def save(root, rnd: Round) -> Path:
    path = round_path(root)
    write_text(path, json.dumps(to_json(rnd), indent=1) + "\n")
    return path


def load(root) -> Round | None:
    path = common.check_input(round_path(root), kind="round file")
    if not path.exists():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise common.Refused(f"round file: cannot be read ({type(exc).__name__})") from None
    return from_json(data)


def ensure(store, root, model_id: str, *, say=print) -> Round:
    """The saved round, or a new one built from the library and saved before use."""
    rnd = load(root)
    if rnd is None:
        say("Choosing the reduced round from the library (once; this takes up to a minute)...")
        rnd = build(store, model_id)
        save(root, rnd)
    return rnd


def results(store, rnd: Round) -> dict:
    """sha256 -> the member's effective rating in this round."""
    members = {m.sha256 for m in rnd.members}
    return {r.sha256: r for r in store.ratings_since(rnd.after_rating) if r.sha256 in members}


def progress(store, rnd: Round) -> dict:
    """Counts per tier: members still in the library, members with a verdict in this round, likes and loves."""
    done = results(store, rnd)
    out = {}
    for tier in common.TIERS:
        live = [m.sha256 for m in rnd.members if m.tier == tier and store.has_image(m.sha256)
                and not store.is_blocked(m.sha256)]
        rated = [done[sha] for sha in live if sha in done]
        out[tier] = {"total": len(live), "done": len(rated), "like": sum(r.verdict == "like" for r in rated),
                     "love": sum(r.love for r in rated)}
    out["total"] = sum(out[t]["total"] for t in common.TIERS)
    out["done"] = sum(out[t]["done"] for t in common.TIERS)
    out["love"] = sum(out[t]["love"] for t in common.TIERS)
    return out


def chosen(store, rnd: Round) -> list[tuple[str, bool]]:
    """(sha256, loved) for the members liked in this round: loved first, then in the round's order."""
    done = results(store, rnd)
    liked = [(m.sha256, done[m.sha256].love) for m in rnd.members
             if m.sha256 in done and done[m.sha256].verdict == "like" and store.has_image(m.sha256)
             and not store.is_blocked(m.sha256)]
    return [item for item in liked if item[1]] + [item for item in liked if not item[1]]


class RoundSelector:
    """The rating window's selector during a round: members without a verdict in this round, in the round's order."""

    def __init__(self, store, rnd: Round):
        self.store, self.round = store, rnd

    def next(self, n: int = 1, exclude=()) -> list[str]:
        done, skip, out = results(self.store, self.round), set(exclude), []
        for m in self.round.members:
            if len(out) >= n:
                break
            if m.sha256 not in done and m.sha256 not in skip and self.store.has_image(m.sha256) \
                    and not self.store.is_blocked(m.sha256):
                out.append(m.sha256)
        return out

    def shown(self, sha: str) -> None:
        pass


def summary(store, rnd: Round) -> str:
    p = progress(store, rnd)
    lines = [f"Reduced round of {rnd.created}: {p['done']} of {p['total']} images have a verdict."]
    for tier in common.TIERS:
        t = p[tier]
        lines.append(f"Class {tier}: {t['done']} of {t['total']} rated, {t['like']} liked ({t['love']} loved).")
    return "\n".join(lines)


def main(argv=None) -> int:
    from tastelab import store

    parser = argparse.ArgumentParser(description="Print the reduced round's progress (local only)")
    parser.add_argument("--data", metavar="DIR", help="private Taste Lab data folder")
    args = parser.parse_args(argv)
    try:
        root = common.data_root(args.data)
        with store.Store(root) as db:
            rnd = load(root)
            print(summary(db, rnd) if rnd else "No reduced round yet: start it with rate.py --round.")
    except common.Refused as exc:
        print("rounds: " + " ".join(str(exc).splitlines()), file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
