"""Price complete host evidence with the owner's preapproved charges and stretch."""

import argparse
from collections import Counter
from fractions import Fraction
from hashlib import sha256
import json
from math import ceil
from pathlib import Path
import sys

from played import FEEL_FORM, NO_FEEL, feel_form
from share import COMMIT_LIMIT, HAND, digest, fields_of, hundredths, integer, is_digest, load, numbered, require, share

LABEL = "played by an agent, timed by a model of a person"
CHARGES_PATH = Path(__file__).with_name("time_charges.json")
HOUR_LIMIT = 100
INPUTS = ("key", "button", "drag", "scroll")
# The charges for thinking are the owner's to set. Each is a named row of the table, which has no default here.
THINKING = ("solve_plan", "orbit_plan", "decision", "script_check", "script_design", "diagnosis")
CLASSES = (*INPUTS, "edit", "preview", *THINKING)
EVENTS = {**dict.fromkeys(INPUTS, ""), "edit": " inserted removed", "preview": " id script recipe_sha256",
          "job_start": " id ns", "job_end": " id ns", "script_start": " id input source_sha256",
          "commit": " commit input preview"}


def approval_digest(charges, stretch):
    return digest(sha256(charges).digest() + sha256(stretch).digest())


def seconds(value):
    require(type(value) in (int, Fraction) and value >= 0, "invalid seconds")
    return Fraction(value)


def host_counts(raw, host_sha256, result):
    """Counts, waits, and the reasons why the host's record is not whole."""
    require(digest(raw) == host_sha256, "host: SHA-256 mismatch")
    host = load(raw, "version journal_sha256 written events", "host")
    integer(host["version"], 2, 2)
    require(host["journal_sha256"] == result["journal_sha256"], "host and replay journal mismatch")
    written = fields_of(host["written"], " ".join(EVENTS))
    events, live, starts, previews = Counter(), {}, {}, {}
    inputs, used, ended, applied, reasons = set(), set(), set(), set(), []
    clock = wait = edited = 0

    def pressed(n, event, what):
        """The one input behind a start or a commit."""
        source = event["input"]
        if source is None:
            reasons.append(f"{what} at event {n}: its input is missing")
            return
        require(integer(source, 1) in inputs, "a link names no earlier input")
        require(source not in used, "one input for two actions")
        used.add(source)

    for n, event in numbered(host["events"]):
        kind = event.get("kind")
        require(type(kind) is str and kind in EVENTS, "unknown host event")
        fields_of(event, "n kind" + EVENTS[kind])
        events[kind] += 1
        if kind in INPUTS:
            inputs.add(n)
        elif kind == "edit":
            edited += integer(integer(event["inserted"]) + integer(event["removed"]), 1)
        elif kind == "preview":
            ident, script = integer(event["id"], 1), event["script"]
            require(ident not in previews and is_digest(event["recipe_sha256"]), "duplicate preview or no recipe digest")
            previews[ident] = n, script, event["recipe_sha256"]
            require(script is None or integer(script, 1), "invalid script job")
        elif kind == "commit":
            require(integer(event["commit"], 1) == events[kind], "commit sequence gap")
            require(events[kind] <= result["commit_count"], "a commit that the replay does not have")
            pressed(n, event, "commit")
            origin, recipe = result["recipes"][events[kind] - 1]
            ident = event["preview"]
            if ident is None:
                if origin != HAND:
                    reasons.append(f"commit at event {n}: its preview is missing")
                continue
            require(integer(ident, 1) not in applied, "one preview for two commits")
            applied.add(ident)
            if ident not in previews:
                reasons.append(f"commit at event {n}: its preview is missing")
                continue
            shown, script, prepared = previews[ident]
            require(prepared == recipe, "a commit and its preview have different recipes")
            require(event["input"] is None or shown < event["input"], "a commit's input is older than its preview")
            require(origin == HAND or script is not None, "a scripted commit has a preview of no script")
        elif kind == "script_start":
            ident = integer(event["id"], 1)
            require(ident in live and ident not in starts and is_digest(event["source_sha256"]),
                    "script start has no live job, is doubled or has no exact text digest")
            require(event["input"] is None or integer(event["input"], 1) < live[ident][0],
                    "a script's input is not older than its job")
            pressed(n, event, "script start")
            starts[ident] = n, event["source_sha256"]
        else:
            ident, clock = integer(event["id"], 1), integer(event["ns"], clock)
            if kind == "job_start":
                require(ident not in live and ident not in ended, "duplicate job event")
                live[ident] = n, clock
            else:
                require(ident in live, "job end has no start")
                wait += clock - live.pop(ident)[1]
                ended.add(ident)
    require(not live, "job start has no end")
    for ident, (shown, script, _) in previews.items():
        if script is not None and script not in starts:
            reasons.append(f"preview {ident}: the start of its script is missing")
        require(script not in starts or starts[script][0] < shown, "a preview is older than the start of its script")
    for kind in EVENTS:
        if integer(written[kind]) != events[kind]:
            reasons.append(f"{kind}: the host wrote {written[kind]} events and the file has {events[kind]}")
    if events["commit"] < result["commit_count"]:
        reasons.append(f"commit: the journal has {result['commit_count']} and the host wrote {events['commit']}")
    counts = Counter({kind: events[kind] for kind in (*INPUTS, "preview")}, edit=edited, solve_plan=1, orbit_plan=35,
                     decision=result["commit_count"], script_check=len(starts),
                     script_design=len({source for _, source in starts.values()}), diagnosis=result["diagnoses"])
    return +counts, Fraction(wait, 10**9), reasons


def bill(rates, counts, wait):
    """Seconds by class, and the hours of all; None where a used class has no charge."""
    billed = {"wait": wait} | {key: None if rates[key] is None else rates[key] * counts[key] for key in sorted(counts)}
    return billed, None if None in billed.values() else sum(billed.values()) / 3600


def cut_up(hours):
    return None if hours is None else hundredths(ceil(100 * hours))


def first_feel(raw, journal_sha256):
    """The unit's part on how the program feels: it completes the report, and no verdict reads it."""
    if raw is None:
        return NO_FEEL
    try:
        form = load(raw, "version journal_sha256 " + " ".join(FEEL_FORM), "feel")
        integer(form.pop("version"), 1, 1)
        require(form.pop("journal_sha256") == journal_sha256, "feel and replay journal mismatch")
    except ValueError as exc:
        return {"complete": False, "missing": str(exc)}
    return feel_form(form, "feel")


def judge(host, replay, stretch, charges, *, host_sha256, replay_sha256, approved_sha256, ranges=None, feel=None):
    """`ranges` maps thinking classes to (low, high) charges: the report shows both ends, and no verdict reads them."""
    require(approval_digest(charges, stretch) == approved_sha256, "owner approval: SHA-256 mismatch")
    rates = load(charges, " ".join(CLASSES), "charges")
    for key, rate in rates.items():
        if rate is not None:
            rates[key] = seconds(rate)
            require(rates[key] > 0, "nonpositive charge")
    result = share(replay, replay_sha256=replay_sha256)
    counts, wait, reasons = host_counts(host, host_sha256, result)
    del result["recipes"]
    if not result["solved"]:
        reasons.insert(0, "exact solve missing")
    samples, over = Counter(), set()
    evidence = load(stretch, "version rows", "stretch")
    integer(evidence["version"], 1, 1)
    for _, row in numbered(evidence["rows"]):
        fields_of(row, "n kind units seconds")
        key = row["kind"]
        require(type(key) is str and key in CLASSES, "unknown stretch class")
        units = integer(row["units"], 1, 2**63 - 1 if key == "edit" else 1)
        measured = seconds(row["seconds"])
        samples[key] += 1
        if rates[key] is not None and measured > units * rates[key]:
            over.add(key)
    for key in sorted(counts):
        if rates[key] is None:
            reasons.append(f"{key}: charge is unset")
        if samples[key] < (1 if key in THINKING else 5):
            reasons.append(f"{key}: insufficient stretch rows")
        if key in over:
            reasons.append(f"{key}: a stretch row exceeded its charge")
    billed, total = bill(rates, counts, wait)
    verdict = "not provable" if reasons else "within 100 hours" if total <= HOUR_LIMIT else "above"
    asked = {}
    for end in (0, 1) if ranges else ():
        parts, hours = bill(rates | {key: pair[end] for key, pair in ranges.items()}, counts, wait)
        asked[("low", "high")[end]] = {
            "charges": {key: pair[end] for key, pair in ranges.items()}, "total_hours": hours,
            "hours_cut_up": cut_up(hours), "within_the_limit": None if hours is None else hours <= HOUR_LIMIT,
            "hours_by_class": {key: None if value is None else value / 3600 for key, value in parts.items()}}
    thresholds = {
        "share": {"needed": "at least 95 percent", "scripted": result["credited"],
                  "of": result["credited"] + result["hand"], "percent_cut_down": result["percent_cut_down"],
                  "holds": result["verdict"] == "holds"},
        "commits": {"needed": f"at most {COMMIT_LIMIT}", "count": result["commit_count"],
                    "holds": result["commit_limit_holds"]},
        "hours": {"needed": f"at most {HOUR_LIMIT}", "hours": total, "hours_cut_up": cut_up(total),
                  "holds": verdict == "within 100 hours"},
    }
    return {"label": LABEL, "verdict": verdict, "reasons": reasons, "total_hours": total, "thresholds": thresholds,
            "all_three_hold": all(row["holds"] for row in thresholds.values()), "asked_range": asked or None,
            "first_feel": first_feel(feel, result["journal_sha256"]),
            "hours_by_class": {k: None if v is None else v / 3600 for k, v in billed.items()},
            "host_counts": dict(counts), "stretch_rows": dict(samples), "share": result,
            "input_digests": {"host": host_sha256, "replay": replay_sha256, "approval": approved_sha256}}


def asked_range(texts):
    """The --range arguments: KIND=LOW:HIGH in seconds, for thinking classes only."""
    ranges = {}
    for text in texts:
        key, _, pair = text.partition("=")
        try:
            low, high = map(Fraction, pair.split(":"))
        except (ValueError, ZeroDivisionError):
            raise ValueError("a range is KIND=LOW:HIGH in seconds") from None
        require(key in THINKING and key not in ranges and 0 < low <= high, "a range is for one thinking class, low first")
        ranges[key] = low, high
    return ranges


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("host", "replay", "stretch"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--charges", type=Path, default=CHARGES_PATH)
    for name in ("host-sha256", "replay-sha256", "approved-sha256"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--feel", type=Path, help="the part on how the program feels; without it the report is not complete")
    parser.add_argument("--range", dest="ranges", action="append", default=[], metavar="KIND=LOW:HIGH",
                        help="also show the hours for this range of a thinking charge, in seconds; no verdict reads it")
    parser.add_argument("-o", "--output", type=Path, required=True)
    args = vars(parser.parse_args(argv))
    output, ranges = args.pop("output"), args.pop("ranges")
    try:
        report = judge(**{key: value.read_bytes() if isinstance(value, Path) else value for key, value in args.items()},
                       ranges=asked_range(ranges))
        encoded = json.dumps(report, default=str, indent=2, sort_keys=True)
        with output.open("x", encoding="utf-8", newline="\n") as stream:
            stream.write(encoded + "\n")
    except (OSError, ValueError) as exc:
        print("error: file read or exclusive report write failed" if isinstance(exc, OSError) else f"error: {exc}",
              file=sys.stderr)
        return 2
    print(f"{LABEL}\nVerdict on the time: {report['verdict']}")
    rows = report["thresholds"]
    for name, value in (("share", f"{rows['share']['percent_cut_down']} percent, cut down"),
                        ("commits", rows["commits"]["count"]), ("hours", f"{rows['hours']['hours_cut_up']}, cut up")):
        print(f"{name}: {value}; needed: {rows[name]['needed']}; {'holds' if rows[name]['holds'] else 'does not hold'}")
    for end, row in (report["asked_range"] or {}).items():
        print(f"hours at the {end} end of the asked range: {row['hours_cut_up']}, cut up")
    feel = report["first_feel"]
    print("part on the feel: " + ("complete" if feel["complete"] else f"not complete: {feel['missing']}"))
    return 1 if not report["all_three_hold"] else 0 if feel["complete"] else 3


if __name__ == "__main__":
    sys.exit(main())
