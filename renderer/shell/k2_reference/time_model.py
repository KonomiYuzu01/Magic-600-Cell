"""Price complete host evidence with the owner's preapproved charges and stretch."""

import argparse
from collections import Counter
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path
import sys

from share import FORKED, SCRIPT, digest, fields_of, integer, is_digest, load, numbered, require, share

LABEL = "played by an agent, timed by a model of a person"
CHARGES_PATH = Path(__file__).with_name("time_charges.json")
INPUTS = ("key", "button", "drag", "scroll")
THINKING = ("solve_plan", "orbit_plan", "decision", "script_check", "script_design", "diagnosis")
CLASSES = (*INPUTS, "edit", "preview", *THINKING)
EVENTS = {**dict.fromkeys(INPUTS, ""), "edit": " inserted removed", "preview": " id",
          "job_start": " id ns", "job_end": " id ns", "script_start": " id source_sha256"}


def approval_digest(charges, stretch):
    return digest(sha256(charges).digest() + sha256(stretch).digest())


def seconds(value):
    require(type(value) in (int, Fraction) and value >= 0, "invalid seconds")
    return Fraction(value)


def host_counts(raw, host_sha256, result):
    require(digest(raw) == host_sha256, "host: SHA-256 mismatch")
    host = load(raw, "version journal_sha256 events", "host")
    integer(host["version"], 1, 1)
    require(host["journal_sha256"] == result["journal_sha256"], "host and replay journal mismatch")
    counts = Counter(solve_plan=1, orbit_plan=35, decision=result["commit_count"], diagnosis=result["diagnoses"])
    jobs, sources, previews, seen = {}, set(), set(), set()
    clock = wait = 0
    for _, event in numbered(host["events"]):
        kind = event.get("kind")
        require(type(kind) is str and kind in EVENTS, "unknown host event")
        fields_of(event, "n kind" + EVENTS[kind])
        if kind in INPUTS:
            counts[kind] += 1
        elif kind == "edit":
            counts["edit"] += integer(integer(event["inserted"]) + integer(event["removed"]), 1)
        elif kind == "preview":
            ident = integer(event["id"], 1)
            require(ident not in previews, "duplicate preview")
            previews.add(ident)
        else:
            ident = integer(event["id"], 1)
            require((ident, kind) not in seen, "duplicate job event")
            seen.add((ident, kind))
            if kind == "script_start":
                source = event["source_sha256"]
                require(ident in jobs and is_digest(source), "script start has no live job or exact text digest")
                sources.add(source)
                counts["script_check"] += 1
            else:
                clock = integer(event["ns"], clock)
                if kind == "job_start":
                    jobs[ident] = clock
                else:
                    require(ident in jobs, "job end has no start")
                    wait += clock - jobs.pop(ident)
    require(not jobs, "job start has no end")
    counts.update(preview=len(previews), script_design=len(sources))
    scripted = sum(result["commits_by_origin"].get(k, 0) for k in (SCRIPT, FORKED))
    require(len(previews) >= scripted and (not scripted or sources), "host is missing script or preview evidence")
    require(sum(counts[k] for k in INPUTS) >= counts["decision"] + counts["script_check"], "host is missing inputs")
    return +counts, Fraction(wait, 10**9)


def judge(host, replay, stretch, charges, *, host_sha256, replay_sha256, approved_sha256):
    require(approval_digest(charges, stretch) == approved_sha256, "owner approval: SHA-256 mismatch")
    rates = load(charges, " ".join(CLASSES), "charges")
    for key, rate in rates.items():
        if rate is not None:
            rates[key] = seconds(rate)
            require(rates[key] > 0, "nonpositive charge")
    result = share(replay, replay_sha256=replay_sha256)
    counts, wait = host_counts(host, host_sha256, result)
    samples, over = Counter(), set()
    evidence = load(stretch, "version rows", "stretch")
    integer(evidence["version"], 1, 1)
    for _, row in numbered(evidence["rows"]):
        fields_of(row, "n kind units seconds")
        key = row["kind"]
        require(key in CLASSES, "unknown stretch class")
        units = integer(row["units"], 1, 2**63 - 1 if key == "edit" else 1)
        measured = seconds(row["seconds"])
        samples[key] += 1
        if rates[key] is not None and measured > units * rates[key]:
            over.add(key)
    reasons = [] if result["solved"] else ["exact solve missing"]
    billed = {"wait": wait}
    for key, count in sorted(counts.items()):
        rate = rates[key]
        billed[key] = None if rate is None else rate * count
        if rate is None:
            reasons.append(f"{key}: charge is unset")
        if samples[key] < (1 if key in THINKING else 5):
            reasons.append(f"{key}: insufficient stretch rows")
        if key in over:
            reasons.append(f"{key}: a stretch row exceeded its charge")
    total = None if None in billed.values() else sum(billed.values()) / 3600
    verdict = "not provable" if reasons else "within 100 hours" if total <= 100 else "above"
    return {"label": LABEL, "verdict": verdict, "reasons": reasons, "total_hours": total,
            "hours_by_class": {k: None if v is None else v / 3600 for k, v in billed.items()},
            "host_counts": dict(counts), "stretch_rows": dict(samples), "share": result,
            "input_digests": {"host": host_sha256, "replay": replay_sha256, "approval": approved_sha256}}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("host", "replay", "stretch"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--charges", type=Path, default=CHARGES_PATH)
    for name in ("host-sha256", "replay-sha256", "approved-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = vars(parser.parse_args(argv))
    output = args.pop("output")
    try:
        report = judge(**{key: value.read_bytes() if isinstance(value, Path) else value for key, value in args.items()})
        encoded = json.dumps(report, default=str, indent=2, sort_keys=True)
        with output.open("x", encoding="utf-8") as stream:
            stream.write(encoded + "\n")
    except (OSError, ValueError) as exc:
        print("error: file read or exclusive report write failed" if isinstance(exc, OSError) else f"error: {exc}",
              file=sys.stderr)
        return 2
    print(f"{LABEL}\nVerdict: {report['verdict']}")
    return 0 if report["verdict"] == "within 100 hours" else 1


if __name__ == "__main__":
    sys.exit(main())
