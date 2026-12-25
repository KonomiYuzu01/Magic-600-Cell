"""Count K2 share from independently sealed, exact chronological journal replay."""

from array import array
from collections import Counter
from fractions import Fraction
from functools import cache
from hashlib import sha256
import json
from pathlib import Path
import re
from struct import unpack_from
import sys
from zipfile import ZipFile

ASSETS = Path(__file__).resolve().parents[3] / "assets"
MODEL = "58c83f336e451aa64147fe1b8db2d60d7d43806aa3a35122f8403d5af51253f9"
SCRIPT, FORKED, HAND = "script", "forked", "hand"
ORIGINS = (SCRIPT, FORKED, HAND, "unknown")
FACTORS = ("cycle", "frame_pair", "frame_triple", "buffer_end")
COMMIT_LIMIT = 900
IDENTITY = sha256(b"").hexdigest()  # The effect of a step that moves no slot: it has no pair to list.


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


def table(archive, name, kind, size):
    """One little-endian integer array of a NumPy archive."""
    raw = archive.read(name + ".npy")
    require(raw[:8] == b"\x93NUMPY\x01\x00", "unknown array form")
    end = 10 + unpack_from("<H", raw, 8)[0]
    require(f"'<i{size}'".encode() in raw[10:end], "unknown array type")
    values = array(kind)
    values.frombytes(raw[end:])
    if sys.byteorder != "little":
        values.byteswap()
    return values


@cache
def piece_orbits():
    """The orbit of every piece, from the retained model."""
    manifest = json.loads((ASSETS / "manifest.json").read_bytes())
    path = ASSETS / "model.npz"
    require(manifest["model_id"] == MODEL and digest(path.read_bytes()) == manifest["files"]["assets/model.npz"],
            "the model in assets is not the retained one")
    with ZipFile(path) as archive:
        return table(archive, "orbit_id", "h", 2)


def hundredths(count):
    return f"{count // 100}.{count % 100:02}"


def share(raw, *, replay_sha256):
    require(digest(raw) == replay_sha256, "replay: SHA-256 mismatch")
    replay = load(raw, "version model journal_sha256 solved commits", "replay")
    integer(replay["version"], 2, 2)
    require(replay["model"] == MODEL and is_digest(replay["journal_sha256"]), "wrong replay identity")
    require(type(replay["solved"]) is bool, "missing exact solve result")
    orbits = piece_orbits()
    credited, commits, turns = Counter(), Counter(), Counter()
    recipes, discarded, revisited, seen_home = [], [], [], set()
    diagnoses = 0
    for n, row in numbered(replay["commits"]):
        fields_of(row, "n origin undone discarded recipe_sha256 steps")
        origin, undone, dropped, steps = (row[k] for k in ("origin", "undone", "discarded", "steps"))
        require(type(origin) is str and origin in ORIGINS and type(undone) is type(dropped) is bool,
                "invalid commit provenance or fate")
        require(is_digest(row["recipe_sha256"]), "missing exact recipe digest")
        require(type(steps) is list and 1 <= len(steps) <= 256, "invalid recipe size")
        origin = HAND if origin == "unknown" else origin
        recipes.append([origin, row["recipe_sha256"]])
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
            require(step["effect_sha256"] != IDENTITY or not (step["factors"] or step["home"]),
                    "a step that moves nothing has a factor or a homecoming")
            factors, eligible = set(), []
            for effect in step["factors"]:
                require(type(effect) is list and len(effect) == 2, "invalid orbit effect")
                orbit = integer(effect[0], 0, 34)
                require(orbit not in factors and type(effect[1]) is str and effect[1] in FACTORS,
                        "invalid factor effect")
                factors.add(orbit)
            for home in step["home"]:
                require(type(home) is list and len(home) == 3, "invalid permanent homecoming")
                piece, orbit = integer(home[0], 0, len(orbits) - 1), integer(home[1], 0, 34)
                require(piece not in seen_home and type(home[2]) is bool, "invalid or duplicate homecoming")
                require(orbits[piece] == orbit, "the model puts this piece in another orbit")
                seen_home.add(piece)
                if orbit in factors:
                    eligible.append(home[2])
            if origin != HAND and eligible:
                credited[origin] += 1
                if any(eligible):
                    revisited.append([n, index])
        turns[origin] += integer(length, 1, 3_000_000)
    # Handwork counts one unit per turn: on this model a single turn can be an O00 factor.
    hand, credit, count = turns[HAND], credited.total(), commits.total()
    percent = hundredths(10_000 * credit // (credit + hand)) if credit + hand else None
    return {
        "verdict": "holds" if replay["solved"] and credit and 19 * hand <= credit else "not provable",
        "solved": replay["solved"], "journal_sha256": replay["journal_sha256"], "replay_sha256": replay_sha256,
        "commit_count": count, "commit_limit_holds": 0 < count <= COMMIT_LIMIT, "diagnoses": diagnoses,
        "commits_by_origin": dict(commits), "turns_by_origin": dict(turns), "hand": hand,
        "credited": credit, "credited_by_origin": dict(credited), "percent_cut_down": percent,
        "discarded_commits": discarded, "credited_with_previously_home_pieces": revisited, "recipes": recipes,
    }
