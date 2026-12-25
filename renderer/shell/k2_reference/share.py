"""Count K2 share from independently sealed, exact chronological journal replay."""

from collections import Counter
from fractions import Fraction
from hashlib import sha256
import json
import re

MODEL = "58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9"
SCRIPT, FORKED, HAND = "script", "forked", "hand"
ORIGINS = (SCRIPT, FORKED, HAND, "unknown")
FACTORS = ("cycle", "frame_pair", "frame_triple", "buffer_end")
COMMIT_LIMIT = 900


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(raw):
    return sha256(raw).hexdigest()


def is_digest(value):
    return type(value) is str and re.fullmatch("[0-9a-f]{64}", value) is not None


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON field")
    return result


def load(raw, fields, role):
    def decimal(value):
        require(abs(int(value.lower().partition("e")[2] or 0)) <= 4300, "decimal exponent out of range")
        return Fraction(value)
    try:
        value = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object,
                           parse_float=decimal, parse_constant=Fraction)
    except (ValueError, RecursionError, OverflowError):
        raise ValueError(f"{role}: invalid JSON") from None
    return fields_of(value, fields)


def fields_of(value, names):
    require(type(value) is dict and value.keys() == set(names.split()), "wrong record fields")
    return value


def integer(value, low=0, high=2**63 - 1):
    require(type(value) is int and low <= value <= high, "integer out of range")
    return value


def numbered(rows):
    require(type(rows) is list, "expected a record list")
    for n, row in enumerate(rows, 1):
        require(type(row) is dict and type(row.get("n")) is int and row["n"] == n, "record sequence gap")
        yield n, row


def at_most(turns):
    """One unit per turn. On this model a single turn can be an O00 factor."""
    return turns


def share(raw, *, replay_sha256):
    require(digest(raw) == replay_sha256, "replay: SHA-256 mismatch")
    replay = load(raw, "version model journal_sha256 solved commits", "replay")
    integer(replay["version"], 1, 1)
    require(replay["model"] == MODEL and is_digest(replay["journal_sha256"]), "wrong replay identity")
    require(type(replay["solved"]) is bool, "missing exact solve result")
    credited, commits, turns = Counter(), Counter(), Counter()
    discarded, revisited, seen_home = [], [], set()
    diagnoses = 0
    for n, row in numbered(replay["commits"]):
        fields_of(row, "n origin undone discarded steps")
        origin, undone, dropped, steps = (row[k] for k in ("origin", "undone", "discarded", "steps"))
        require(origin in ORIGINS and type(undone) is type(dropped) is bool, "invalid commit provenance or fate")
        require(type(steps) is list and 1 <= len(steps) <= 256, "invalid recipe size")
        origin = HAND if origin == "unknown" else origin
        commits[origin] += 1
        diagnoses += undone or dropped
        if dropped:
            discarded.append(n)
        length = 0
        for index, step in enumerate(steps, 1):
            fields_of(step, "turns effect_sha256 factors home")
            length += integer(step["turns"], 1, 3_000_000)
            require(is_digest(step["effect_sha256"]), "missing exact effect digest")
            require(type(step["factors"]) is list and type(step["home"]) is list, "wrong step evidence")
            factors, eligible = set(), []
            for effect in step["factors"]:
                require(type(effect) is list and len(effect) == 2, "invalid orbit effect")
                orbit = integer(effect[0], 0, 34)
                require(orbit not in factors and effect[1] in FACTORS, "invalid factor effect")
                factors.add(orbit)
            for home in step["home"]:
                require(type(home) is list and len(home) == 3, "invalid permanent homecoming")
                piece, orbit = integer(home[0], 0, 177_119), integer(home[1], 0, 34)
                require(piece not in seen_home and type(home[2]) is bool, "invalid or duplicate homecoming")
                seen_home.add(piece)
                if orbit in factors:
                    eligible.append(home[2])
            if origin != HAND and eligible:
                credited[origin] += 1
                if any(eligible):
                    revisited.append([n, index])
        turns[origin] += integer(length, 1, 3_000_000)
    hand, credit, count = at_most(turns[HAND]), credited.total(), commits.total()
    return {
        "verdict": "holds" if replay["solved"] and credit and 19 * hand <= credit else "not provable",
        "solved": replay["solved"], "journal_sha256": replay["journal_sha256"], "replay_sha256": replay_sha256,
        "commit_count": count, "commit_limit_holds": 0 < count <= COMMIT_LIMIT, "diagnoses": diagnoses,
        "commits_by_origin": dict(commits), "turns_by_origin": dict(turns), "hand": hand,
        "credited": credit, "credited_by_origin": dict(credited), "discarded_commits": discarded,
        "credited_with_previously_home_pieces": revisited,
    }
