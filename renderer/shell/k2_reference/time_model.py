"""K2's fixed-charge time judge. The owner and driver supply the trusted digests."""

import argparse
from collections import Counter
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

LABEL = "played by an agent, timed by a model of a person"
THRESHOLD_HOURS = 100
CHARGES_PATH = Path(__file__).with_name("time_charges.json")
PREVIEW = "complicated_preview_inspection"
ACTION_CLASSES = {"key_prose", "key_code", "press"}
THINKING = {
    "planning", "original_script_design", "debugging", "new_orbit_adaptation",
    "buffer_end_reasoning", "geometric_comparison", PREVIEW,
}
PUBLISHED = {
    "key_prose": Fraction("1.20"), "key_code": Fraction("1.20"), "point": Fraction("1.50"),
    "device_change": Fraction("0.40"), "routine_prep": Fraction(2), "read_prose": Fraction(12, 35),
}
OWNER = THINKING | {"press", "drag", "scroll"}
UNITS = {name: "episode" for name in OWNER | PUBLISHED.keys()}
UNITS.update(key_prose="character", key_code="character", read_prose="word")


def _require(condition, message):
    if not condition:
        raise ValueError(message)


def _digest(raw):
    return sha256(raw).hexdigest()


def _decimal(token):
    exponent = token.lower().partition("e")[2]
    _require(not exponent or abs(int(exponent)) <= 4300, "decimal exponent out of range")
    return Fraction(token)


def _object(pairs):
    result = dict(pairs)
    _require(len(result) == len(pairs), "duplicate JSON field")
    return result


def _load(raw, where):
    try:
        return json.loads(raw.decode("utf-8"), object_pairs_hook=_object,
                          parse_float=_decimal, parse_constant=Fraction)
    except (ValueError, RecursionError) as exc:
        raise ValueError(f"{where}: invalid JSON number, encoding, or object") from exc


def _fields(obj, fields, where):
    _require(type(obj) is dict and obj.keys() == fields, f"{where}: wrong fields")


def _seconds(value, where):
    _require(type(value) in (int, Fraction) and value >= 0, f"{where}: expected nonnegative seconds")
    return Fraction(value)


def _charges(raw):
    table = _load(raw, "charges")
    _fields(table, UNITS.keys(), "charges")
    charges = {}
    for name, entry in table.items():
        _fields(entry, {"unit", "seconds", "source"}, name)
        _require(entry["unit"] == UNITS[name], f"{name}: wrong unit")
        source, value = entry["source"], entry["seconds"]
        _require(type(source) is str and source.strip(), f"{name}: missing source")
        if type(value) is str and re.fullmatch(r"[0-9]+/[1-9][0-9]*", value):
            value = Fraction(value)
        charge = None if value is None else _seconds(value, name)
        if name in PUBLISHED:
            _require(charge == PUBLISHED[name], f"{name}: wrong published charge")
        elif charge is not None:
            _require(charge > 0, f"{name}: expected a positive charge")
        charges[name] = charge
    return charges


def _record(raw, role):
    lines = raw.splitlines(keepends=True)
    _require(lines, f"{role}: missing footer")
    body, footer = lines[:-1], _load(lines[-1], f"{role} footer")
    _fields(footer, {"rows", "sha256"}, f"{role} footer")
    _require(type(footer["rows"]) is int and footer["rows"] == len(body), f"{role}: wrong row count")
    _require(footer["sha256"] == _digest(b"".join(body)), f"{role}: footer digest mismatch")
    for n, line in enumerate(body, 1):
        where = f"{role} row {n}"
        row = _load(line, where)
        _require(type(row) is dict, f"{where}: expected an object")
        name = row.get("class")
        _require(type(name) is str and (name in UNITS or name == "wait"), f"{where}: unknown class")
        measured = role == "stretch" or name == "wait"
        fields = {"n", "class", "units"}
        _fields(row, fields | {"seconds"} if measured else fields, where)
        _require(type(row["n"]) is int and row["n"] == n, f"{where}: wrong sequence number")
        units = row["units"]
        _require(type(units) is int and units > 0, f"{where}: expected positive integer units")
        if name == "wait" or UNITS[name] == "episode":
            _require(units == 1, f"{where}: expected one unit per episode")
        yield name, units, _seconds(row["seconds"], where) if measured else None


def judge(run, stretch, charges, *, run_sha256, charges_sha256, commits, previews, script_starts):
    """Score sealed bytes against the counts obtained independently from the host."""
    host = {"commits": commits, "previews": previews, "script_starts": script_starts}
    for name, count in host.items():
        _require(type(count) is int and count >= 0, f"{name}: expected a nonnegative integer")
    digests = {
        "run": _digest(run), "stretch": _digest(stretch), "charges": _digest(charges),
        "host_counts": _digest(json.dumps(host, sort_keys=True, separators=(",", ":")).encode("ascii")),
    }
    for role, approved in (("charges", charges_sha256), ("run", run_sha256)):
        _require(type(approved) is str and digests[role] == approved.lower(), f"{role}: SHA-256 mismatch")
    charges = _charges(charges)
    totals, actions = {}, 0
    for name, units, seconds in _record(run, "run"):
        actions += name in ACTION_CLASSES
        if name == PREVIEW:
            continue
        charge = seconds if name == "wait" else charges[name]
        totals[name] = None if charge is None else totals.get(name, 0) + charge * units
    _require(actions >= commits + script_starts, "run: too few press or key rows for commits and script starts")
    if previews:
        charge = charges[PREVIEW]
        totals[PREVIEW] = None if charge is None else charge * previews

    counts, longest, over = Counter(), {}, set()
    for name, units, seconds in _record(stretch, "stretch"):
        counts[name] += 1
        longest[name] = max(longest.get(name, 0), seconds)
        charge = seconds if name == "wait" else charges[name]
        if charge is not None and seconds > charge * units:
            over.add(name)

    reasons = []
    for name, total in sorted(totals.items()):
        if total is None:
            reasons.append(f"{name}: charge is unset")
        minimum = 0 if name == "wait" else 1 if name in THINKING else 5
        if counts[name] < minimum:
            reasons.append(f"{name}: stretch needs at least {minimum} " + ("row" if minimum == 1 else "rows"))
        if name in over:
            reasons.append(f"{name}: a stretch row exceeded its charge")
    hours = {name: None if total is None else total / 3600 for name, total in sorted(totals.items())}
    owner = [value for name, value in hours.items() if name in OWNER]
    owner_hours = None if None in owner else sum(owner, Fraction())
    total_hours = None if None in hours.values() else sum(hours.values(), Fraction())
    verdict = "not provable"
    if not reasons:
        verdict = "within 100 hours" if total_hours <= THRESHOLD_HOURS else "above"
    return {
        "label": LABEL, "verdict": verdict, "threshold_hours": THRESHOLD_HOURS, "reasons": reasons,
        "statement": "This is a sum of charges with no predictive claim.",
        "hours_by_class": hours, "owner_hours": owner_hours, "total_hours": total_hours,
        "input_digests": digests, "host_counts": host, "stretch_longest_seconds": longest,
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("stretch", type=Path)
    parser.add_argument("--charges", type=Path, default=CHARGES_PATH)
    for flag in ("--run-sha256", "--charges-sha256"):
        parser.add_argument(flag, required=True)
    for flag in ("--commits", "--previews", "--script-starts"):
        parser.add_argument(flag, type=int, required=True)
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        report = judge(args.run.read_bytes(), args.stretch.read_bytes(), args.charges.read_bytes(),
                       run_sha256=args.run_sha256, charges_sha256=args.charges_sha256,
                       commits=args.commits, previews=args.previews, script_starts=args.script_starts)
        encoded = json.dumps(report, default=str, indent=2, sort_keys=True) + "\n"
        with args.output.open("x", encoding="utf-8", newline="\n") as output:
            output.write(encoded)
    except FileExistsError:
        print("error: output already exists", file=sys.stderr)
        return 2
    except OSError as exc:
        print(f"error: file access failed ({exc.strerror})", file=sys.stderr)
        return 2
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(f"{LABEL}\nVerdict: {report['verdict']}")
    return 0 if report["verdict"] == "within 100 hours" else 1


if __name__ == "__main__":
    sys.exit(main())
