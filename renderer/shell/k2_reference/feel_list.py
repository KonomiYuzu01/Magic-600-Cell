"""From the units' reports on the feel to one list that is worked off (docs/progress/1.0/k2-first-feel.md, sections 4 and 5; packet.md, section 7).
feel.py starts it:

    take FILE UNIT             keeps a second reader's list with the unit, once
    gather RUN --out FOLDER [--failed UNIT]... [--passed UNIT]...
                               writes list.json and list.md from all units under the folder RUN
    check LIST                 ends with 1 and names every row that is still open

RUN holds the units' folders at any depth. A unit's folder holds its file `unit.json`, the evidence that play.py left, and `second.json`, the
second reader's list, which names the unit and the end of the evidence that it was written from. `gather` puts `shown.json` there when it
shows a solver's list without a second one, and after that `take` takes none.

`--failed` and `--passed` hand on what the checker says of a unit that has ended. What was handed on once stays, and only a failure takes the
place of the other. In run1 and run2 every unit that finished needs its verdict; until then a row `no-verdict` is missing, and nobody's word
closes it.

list.json has the format "m600-k2-feel-list/1" and holds
    units      every unit with its level, its end, the checker's verdict, whether report and second list are there, and how many rows it has
    rows       a `fault` for each unit that failed or stopped, for each thing that is plainly broken and for each suggestion at a place where a
               person would give up, and a `suggestion` for each other one, in the readers' own words. `by` is who wrote it, `whose` who speaks
               of this moment, `beside` the other reader's rows about it, and `evidence` the place: a row of the unit's evidence, or
               second.json, and the number there
    keep       the things that must not change, in the same way
    missing    what keeps a unit from having all its rows. A row that is not gathered again stays, with `gathered` false. If its unit is there,
               what was missing has come, or another row says what is missing now; if not, the row is as open as before
A person writes into three fields only, and a second gathering keeps what stands there:
    closed     of a fault: {"commit", "test"} or {"commit", "walk"}, which shows it, or {"owner": the word and its date}. The test is a file
               of tests in this checkout, or one test in it as FILE::NAME. What is missing is closed by the owner's word alone, and for
               the reason that stands beside it: with another reason the row is open again. A report that nobody was asked for, after a stop
               that is neither the solver's nor the product's, needs no word
    choice     of a suggestion: {"is": "taken", "later" or "no", "by": whose word it is}
    clause     of each change that a reader suggests, also at a place where a person would give up: the clause of an ADR that it would touch,
               like "ADR-D03.16", or several with commas between, or "none"
list.md is the same for reading, and nothing is read from it. After what is missing come the changes to the design, the large ones of the whole
run before the small ones, and in each the first of every report before the second.

Nothing is written if a report belongs to another run or unit, if the old list cannot be read, holds a row that is gone or says something else
in one, or if a text names a path of the machine, the account, a private text or a key. As long as the second reader's list of a unit is not
there, the solver's stays out of both files, unless the owner's word closed that row: the next gathering shows it then, and no second list is
taken any more. A damaged evidence or list is never an empty one: it stands under `missing`. Nothing here gives a score, and nothing merges
two views into new words. Both files are private like the evidence.

Standard library only.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402
import feel  # noqa: E402
import record  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
from driver import LASTING, fault  # noqa: E402

LIST, SECOND, SHOWN = "m600-k2-feel-list/1", "m600-k2-feel-second/1", "m600-k2-feel-shown/1"
READERS = {"solver": "s", "second reader": "r"}  # and the letter of their rows
LETTER = {"suggestions": "", "broken": "b", "keep": "k"}  # and the one of the part of the report
CLAUSES = re.compile(r"none|ADR-[A-Z]\d+\.\d+(?:, ADR-[A-Z]\d+\.\d+)*")
HELD = ("no-second", "second-damaged")  # what keeps the solver's list out
ASKED = ("finished", "solver", "product")  # after an end of these classes the driver asks for the report
UNASKED = "nobody was asked for the report on the feel, because the private record was lost"
LONG = ("ES", "EJ")
LEVEL = {unit: people["level"] for people in feel.FEEL["people"] for unit in people["units"]}
CHOICES, VERDICTS = ("taken", "later", "no"), ("passed", "failed")
PARTS = {"units": ("unit", "report", "rows", "keep"), "rows": ("id", "kind", "unit", "by", "gives_up"), "keep": ("id", "unit"),
         "missing": ("id", "unit", "level", "why", "closed")}
TESTS = re.compile(r"(?:.*/)?(?:test_\w+|\w+_test)\.py|(?:.*/)?tests/.*\.(?:rs|cs|m?js)")  # and each Rust source that holds a test
# What no text of the list may hold. A web address is no path.
PATHS = re.compile(r"\b[a-z]:[\\/](?!/)|\\\\\w|(?<!\w)[\\/](?:users|home)[\\/]\w", re.I)
KEYS = re.compile(r"\bsk-[\w-]{12,}|\bAIza[\w-]{20,}|\bgh[a-z]_\w{20,}|\bPRIVATE KEY\b")
MARKS = re.compile(r"([\\`*_{}\[\]<>|#~&$])")  # what Markdown would take for its own


class Refused(Exception):
    """Nothing is written, for this reason. It names no path and quotes no report."""


def words(text: str) -> str:
    return " ".join(re.findall(r"\w+", text.casefold()))


NAMED = {words(text): one["name"] for one in feel.FEEL["moments"] for text in (one["name"], one["when"])}


def moment(text: str) -> str:
    """The same for two texts that name the same moment: in the same words, or as a fixed moment is called. Other words are another moment
    here, because nobody but a reader can say that they mean the same."""
    return NAMED.get(words(text), words(text))


# ---- one unit ----------------------------------------------------------------------------------------------------------

def folders(run: Path) -> dict[str, Path]:
    """Every unit under this folder by its name. All are of one run."""
    found: dict[str, Path] = {}

    def unread(_: OSError) -> None:
        raise Refused("a folder of the run cannot be read")
    for place, below, files in os.walk(run, onerror=unread):
        folder = Path(place)
        if "unit.json" not in files and "evidence" not in below:
            continue
        below.clear()  # nothing of a unit is another unit
        name = named(folder)
        if name in found:
            raise Refused(f"{name} stands there twice")
        found[name] = folder
    if not found:
        raise Refused("there is no unit in this folder")
    if len(runs := sorted({name.partition("/")[0] for name in found})) > 1:
        raise Refused(f"the folder holds units of more than one run: {', '.join(runs)}")
    return dict(sorted(found.items()))


def named(folder: Path) -> str:
    """The unit's name, as its file and all of its evidence say it."""
    said = []
    if (folder / "unit.json").exists():
        try:
            said.append(check.load(folder / "unit.json")["unit"])
        except (OSError, ValueError, KeyError, TypeError):
            raise Refused("the file of a unit cannot be read") from None
    for log in sorted(folder.glob("*/log-*.jsonl")):
        for line in log.read_bytes().splitlines():
            try:
                row = json.loads(line)
                said += [row["pins"]["unit"]] if "pins" in row else [row["unit"]] if "unit" in row else []
            except (ValueError, KeyError, TypeError):
                continue  # whether the evidence is whole is asked later
    if not said or not all(type(one) is str and spend.UNIT.fullmatch(one) for one in said):
        raise Refused("the name of a unit cannot be read")
    if other := next((one for one in said if one != said[0]), None):
        raise Refused(f"{said[0]} holds the evidence of {other}")
    return said[0]


def ended(folder: Path) -> tuple[list[dict], str]:
    """The rows of a part of a unit, and the digest of the last one. The last row is the result, or there is no end yet."""
    rows, head, torn = record.read(folder)
    if torn or not rows and any(folder.glob("log-*.jsonl")):
        raise record.Damaged("the evidence ends inside of a row")
    return rows, head


def reported(rows: list[dict]) -> dict | None:
    """The row with the report that a unit's evidence holds, if its result says that there is one."""
    given = [row for row in rows if row["kind"] == "report" and row["report"] is not None]
    if len(given) != (rows[-1]["report"] is True) or given and feel.taken(json.dumps(given[0]["report"]))[0] != given[0]["report"]:
        raise record.Damaged("the result and the report do not fit")
    return given[0] if given else None


def second(folder: Path, name: str, head: str) -> dict | None:
    """The second reader's list of this unit, if it stands there."""
    if not (folder / "second.json").exists():
        return None
    try:
        kept = check.load(folder / "second.json")
        fits = kept["format"] == SECOND and set(kept) == {"format", "unit", "head", "report"} and feel.taken(json.dumps(kept["report"]))[0] == kept["report"]
        of, seen = kept["unit"], kept["head"]
    except (OSError, ValueError, KeyError, TypeError):
        fits = False
    if not fits:
        raise record.Damaged("the second reader's list cannot be read")
    if of != name:
        raise Refused(f"{name} holds a second reader's list of {of if spend.UNIT.fullmatch(str(of)) else 'another unit'}")
    if seen != head:
        raise record.Damaged("the second reader's list was written from another evidence")
    return kept["report"]


def take(file: Path, folder: Path) -> str:
    """Keeps a second reader's list with the unit whose evidence it was written from, which the file's name has to say: nothing in an answer
    does. The first one stays: after it a reader may have seen the solver's."""
    name, (report, faults) = named(folder), feel.taken(file.read_text(encoding="utf-8"))
    if not re.search(rf"(?<![0-9A-Za-z]){'[._-]'.join(map(re.escape, name.split('/')))}(?![0-9A-Za-z])", file.name):
        raise Refused(f"the file's name does not say that it is about {name}: it has to hold {name.replace('/', '.')}")
    if faults:
        raise Refused("; ".join(faults))
    rows, head = ended(folder / "evidence")
    if not rows or rows[-1]["kind"] != "result" or rows[-1]["class"] == "paused":
        raise Refused(f"{name} has not ended")
    if (folder / "second.json").exists():
        raise Refused(f"{name} has a second reader's list already")
    if (folder / "shown.json").exists():
        raise Refused(f"{name}: the solver's list was shown already, and no second list is taken after that")
    put({folder / "second.json": {"format": SECOND, "unit": name, "head": head, "report": report}})
    return f"it fits, and is kept with {name}"


# ---- the list ----------------------------------------------------------------------------------------------------------

def over(name: str, folder: Path) -> tuple[str, list[dict], str, str]:
    """The part in which the unit ended, its rows, their last digest, and how the unit ended. Without an end there are no rows, and the last
    word says why."""
    rows, head = ended(folder / "evidence")
    if rows:
        last = rows[-1]
        if last["kind"] != "result" or last["class"] == "paused":
            return "evidence", [], "", "it rests" if last["kind"] == "result" else "its evidence has no result yet"
        return "evidence", rows, head, f"{last['class']}: {last['reason']}"
    for part in sorted((path.name for path in folder.glob("entry-*")), key=lambda one: int(one.partition("-")[2]))[-1:]:
        rows, head = ended(folder / part)
        last = rows[-1] if rows else {"kind": ""}
        if last["kind"] == "result" and last.get("record") == "lost":  # as play.py says it then
            return part, rows, head, "infrastructure: incomplete evidence"
        met = {last["reason"], *(one for one, _ in last.get("also", ()))} if last["kind"] == "result" else set()
        if last["kind"] == "result" and last["stops_run"] and (name.split("/")[1] not in LONG or met & LASTING):  # a long unit goes on after the others
            return part, rows, head, f"{last['class']}: {last['reason']}"
    return "", [], "", "its task was not begun"


def unit(name: str, folder: Path, verdict: str | None, released: set[tuple[str, str]]) -> dict:
    """What one unit gives to the list. `verdict` is the checker's, and `released` holds each lack of a second list, with its reason, for which
    the owner's word lets the solver's in."""
    dot, level = name.replace("/", "."), LEVEL.get(name.split("/")[1])
    if level is None:
        raise Refused(f"{name} is a unit of no task")
    own = {"unit": name, "level": level}
    found = {"units": [own | {"end": None, "verdict": verdict, "report": "missing", "second": "missing", "rows": 0, "keep": 0}],
             "rows": [], "keep": [], "missing": []}

    def misses(what: str, why: str) -> None:
        found["missing"].append({"id": f"{dot}.{what}"} | own | {"why": why, "closed": None})
    try:
        part, rows, head, said = over(name, folder)
        if not rows:
            misses("not-ended" if part else "not-begun", said)
            return found
        row = reported(rows) if part == "evidence" else None
    except (record.Damaged, KeyError, TypeError) as error:
        misses("damaged", str(error) if isinstance(error, record.Damaged) else "a row of the evidence is none of the driver's")
        return found
    asked, shown, lack = said.partition(":")[0] in ASKED, (folder / "shown.json").exists(), None
    try:
        seen = second(folder, name, head)
        if seen is None and (asked or row):
            lack = ("no-second", "the second reader's list is not there")
    except record.Damaged as error:
        seen, lack = None, ("second-damaged", str(error))
    if seen and shown:
        raise Refused(f"{name}: the solver's list was shown before this second reader's stood there")
    held = row is not None and seen is None and not shown and (f"{dot}.{lack[0]}", lack[1]) not in released
    found["units"][0] |= {"end": said} | {of: "there" for of, one in (("report", row), ("second", seen)) if one} | ({"report": "held back"} if held else {})
    finished = said.startswith("finished")
    if verdict == "failed" or not finished:
        by = "checker" if finished else "driver"
        found["rows"].append({"id": f"{dot}.end", "kind": "fault"} | own | dict.fromkeys(feel.FORM["suggestions"]["fields"]) | {
            "moment": "the end of the unit", "seen": f"The unit ended as {said}." if by == "driver" else "The checker says that the task failed.",
            "by": by, "whose": by, "beside": [], "evidence": {"unit": name, "part": part, "row": rows[-1]["n"], "number": None}, "end": said, "closed": None})
    if row is None:
        unasked = rows[-1].get("record") == "lost" and rows[-1].get("report") is None
        misses("no-report", UNASKED if unasked else "the report on the feel is not there")
    if lack:
        misses(*lack)
    if finished and verdict is None and name.partition("/")[0] in spend.FORMAL:
        misses("no-verdict", "the checker's verdict was not handed on")
    if held:
        return counted(found)
    for by, report, place in (("solver", row and row["report"], {"part": "evidence", "row": row and row["n"]}),
                              ("second reader", seen, {"part": "second.json", "row": None})):
        for group in LETTER if report else ():
            for number, one in enumerate(report[group], 1):
                own_words = own | one | {"by": by, "whose": by, "beside": [], "evidence": {"unit": name} | place | {"number": number}, "end": said}
                label = {"id": f"{dot}.{READERS[by]}{LETTER[group]}{number}"}
                if group == "keep":
                    found["keep"].append(label | own_words)
                elif group == "broken":
                    found["rows"].append(label | {"kind": "fault"} | dict.fromkeys(feel.FORM["suggestions"]["fields"]) | own_words | {"closed": None})
                else:
                    kind, written = ("fault", "closed") if one["gives_up"] else ("suggestion", "choice")
                    found["rows"].append(label | {"kind": kind} | own_words | {written: None, "clause": None})
    both = [one for one in (*found["rows"], *found["keep"]) if one["by"] in READERS]
    for one in both:
        if beside := [other["id"] for other in both if other["by"] != one["by"] and moment(other["moment"]) == moment(one["moment"])]:
            one |= {"beside": beside, "whose": "both"}
    return counted(found)


def counted(found: dict) -> dict:
    found["units"][0] |= {part: len(found[part]) for part in ("rows", "keep")}
    return found


def gathered(units: dict[str, Path], verdicts: dict[str, str], released: set[tuple[str, str]]) -> dict:
    """The list of this run, as if nobody had written into it."""
    name = next(iter(units)).partition("/")[0]
    whole = {"format": LIST, "run": name, "units": [], "rows": [], "keep": [], "missing": []}
    for one, folder in units.items():
        for part, rows in unit(one, folder, verdicts.get(one), released).items():
            whole[part] += rows
    if name in spend.FORMAL:
        played = {one.split("/")[1] for one in units}
        whole["missing"] += [{"id": f"{name}.{task}.no-unit", "unit": f"{name}/{task}", "level": level, "why": "no unit of this task is there", "closed": None}
                             for task, level in LEVEL.items() if task not in played and (name not in spend.PART_OF or task in check.LONG_IDS)]
    return whole


def load(path: Path) -> dict:
    """A list as it stands there, if it is one."""
    try:
        whole = check.load(path)
        ids = [row["id"] for part in ("rows", "keep", "missing") for row in whole[part]]
        fits = whole["format"] == LIST and type(whole["run"]) is str and all(type(one) is str for one in ids) and len(ids) == len(set(ids)) \
            and all(set(fields) <= set(row) for part, fields in PARTS.items() for row in whole[part])
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError):
        fits = False
    if not fits:
        raise Refused("the old list cannot be read")
    return whole


def here(row: dict, whole: dict) -> bool:
    """Whether the unit of something missing, or one of its task, is in this list."""
    return any(f"{one['unit']}/".startswith(f"{row['unit']}/") for one in whole["units"])


def carry(old: dict, whole: dict) -> list[str]:
    """Takes over what a person wrote into the old list. Every row of it has to be there again, in the same words; only something missing may be
    gone, and it stays with a mark. The answer is what was not taken over."""
    if old["run"] != whole["run"]:
        raise Refused(f"the old list is that of the run {old['run'] if re.fullmatch(r'[a-z0-9-]+', old['run']) else 'with another name'}")
    for part in ("rows", "keep"):
        now = {row["id"]: row for row in whole[part]}
        for row in old[part]:
            mine = now.get(row["id"])
            if mine is None:
                raise Refused(f"{row['id']} of the old list is not in what was gathered")
            written = {name: row[name] for name in ("closed", "choice", "clause") if name in row and name in mine}
            if row != mine | written:
                raise Refused(f"{row['id']} says something else in the old list than in what was gathered")
            mine |= written
    said, now = [], {row["id"]: row for row in whole["missing"]}
    for row in old["missing"]:
        if row["id"] not in now:
            whole["missing"].append(row | {"gathered": False})
        elif row["why"] == now[row["id"]]["why"]:
            now[row["id"]]["closed"] = row["closed"]
        elif row["closed"] is not None:
            said.append(f"{row['id']}: its reason is another one now, and what closed it was not taken over")
    return said


def searched(whole: dict, units: dict[str, Path]) -> list[str]:
    """Looks through all texts for what may not leave the machine. The answer is what could not be looked for."""
    said, texts = [], surroundings.private(None)
    for name, folder in units.items():
        if (folder / "unit.json").exists() and (place := check.load(folder / "unit.json").get("private")):
            if Path(place).is_file():
                texts += surroundings.private(Path(place))
            else:
                said.append(f"{name}: its list of private texts is not there, and only the names of this machine were looked for")
    search = surroundings.Search(list(dict.fromkeys(texts)), next(iter(units.values())) / "evidence" / "none", {})  # a folder without a file
    for row in (*whole["rows"], *whole["keep"], *whole["missing"]):
        for field, value in row.items():
            text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
            if PATHS.search(text) or KEYS.search(text) or search.within("", text.encode()):
                place = f"; its place is {json.dumps(row['evidence'])}" if "evidence" in row else ""
                raise Refused(f"{row['id']}: `{field}` names a path, the account, a private text or a key{place}")
    return said


def readable(whole: dict) -> str:
    """The list for reading: for each unit its moments, and side by side what each reader says of one."""
    def text(value: object) -> str:
        if value is None or isinstance(value, bool):
            return {None: "", True: "yes", False: "no"}[value]
        return MARKS.sub(r"\\\1", value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)).replace("\r\n", "\n").replace("\r", "\n").replace("\n", "<br>")

    def table(rows: list[dict], fields: tuple[str, ...]) -> list[str]:
        lines = [["", *(f"{row['id']} ({row['by']})" for row in rows)], ["---"] * (len(rows) + 1)]
        lines += [[name.replace("_", " "), *(text(row.get(name)) for row in rows)] for name in fields if any(row.get(name) is not None for row in rows)]
        return [*(f"| {' | '.join(line)} |" for line in lines), ""]

    def state(row: dict) -> str:
        value = row.get("closed", row.get("choice"))
        return "open" if value is None else json.dumps(value, ensure_ascii=False)
    faults = [row for row in whole["rows"] if row["kind"] == "fault"]
    lacks = {kind: [row for row in whole["missing"] if (row.get("gathered") is False) == kind] for kind in (False, True)}
    lines = [f"# How {whole['run']} felt in the hands", "",
             "Made by `feel.py gather` from list.json; write into that file, not here. The words are the readers' own. Both are models, and their",
             "reports are estimates of what a person would feel.", "",
             f"{len(whole['units'])} units, {len(faults)} faults, {len(whole['rows']) - len(faults)} suggestions, {len(whole['keep'])} things to keep, "
             f"{len(lacks[False])} missing.", ""]
    for kind, head in ((False, "Missing"), (True, "Missing before, and not gathered again")):
        if lacks[kind]:
            lines += [f"## {head}", "", *(f"- {row['id']} ({row['level']}): {text(row['why'])}. "
                                          f"{'Its unit is there now' if kind and here(row, whole) else text(state(row))}" for row in lacks[kind]), ""]
    changes = sorted((row for row in whole["rows"] if "clause" in row), key=lambda row: row["evidence"]["number"])
    lines += ["## Changes to the design", ""] if changes else []
    for size in feel.FORM["suggestions"]["fields"]["size"] if changes else ():
        lines += [f"### {size.capitalize()}", "", "|  | level | change | rule | gives up | clause | state |", "|" + " --- |" * 7,
                  *(f"| {row['id']} ({row['by']}) | " + " | ".join(text(value) for value in (
                      row["level"], row["change"], row["rule"], row["gives_up"], row["clause"] or "not named yet", state(row))) + " |"
                    for row in changes if row["size"] == size), ""]
    for one in whole["units"]:
        lines += [f"## {one['unit']} ({one['level']})", "", f"End: {one['end'] or 'none yet'}. Report: {one['report']}. Second reader's list: {one['second']}. "
                  f"Checker: {one['verdict'] or 'nothing yet'}.", ""]
        groups: dict[str, list[dict]] = {}
        for row in whole["rows"]:
            if row["unit"] == one["unit"]:
                groups.setdefault(moment(row["moment"]) if row["by"] in READERS else row["id"], []).append(row | {"state": text(state(row))})
        for rows in groups.values():
            lines += table(rows, ("kind", *feel.FORM["suggestions"]["fields"], "expected", "clause"))[:-1]
            lines += [f"| state | {' | '.join(row['state'] for row in rows)} |", ""]
        if keeps := [row for row in whole["keep"] if row["unit"] == one["unit"]]:
            lines += ["Must not change:", ""]
            for row in keeps:
                lines += table([row], tuple(feel.FORM["keep"]["fields"]))
    return "\n".join(lines).rstrip("\n") + "\n"


def put(files: dict[Path, object]) -> None:
    """Writes all of them beside their places, and only then puts one after the other in its place. Until then the old one stays."""
    fresh = {path.with_name(path.name + ".new"): path for path in files}
    for new, path in fresh.items():
        value = files[path]
        with open(new, "wb") as file:
            file.write((value if isinstance(value, str) else json.dumps(value, indent=1, ensure_ascii=False) + "\n").encode("utf-8"))
            file.flush()
            os.fsync(file.fileno())
    for new, path in fresh.items():
        for wait in (0.1, 0.5, 2, None):
            try:
                os.replace(new, path)
                break
            except PermissionError:  # Windows: a scanner may have the old one open for a moment
                if wait is None:
                    raise
                time.sleep(wait)


def gather(run: Path, out: Path, failed: set[str], passed: set[str]) -> tuple[dict, list[str]]:
    units = folders(run)
    if any(out.resolve().is_relative_to(folder.resolve()) for folder in units.values()):
        raise Refused("the folder for the list lies in a unit's own")
    if other := sorted((failed | passed) - set(units)):
        raise Refused(f"{other[0] if spend.UNIT.fullmatch(other[0]) else 'a unit with a verdict'} is no unit of this folder")
    old, before, released = load(out / "list.json") if (out / "list.json").exists() else None, {}, set()
    if old:
        before = {one["unit"]: one["verdict"] for one in old["units"] if one["unit"] in units and one.get("verdict") in VERDICTS}
        before |= {row["unit"]: "failed" for row in old["rows"] if row["by"] == "checker"}
        released = {(row["id"], row["why"]) for row in old["missing"] if row["id"].endswith(HELD) and not waived(row["closed"])}
    if both := sorted(passed & (failed | {name for name, verdict in before.items() if verdict == "failed"})):
        raise Refused(f"{both[0]} is handed on as failed and as passed")
    whole = gathered(units, before | dict.fromkeys(passed, "passed") | dict.fromkeys(failed, "failed"), released)
    if other := [one["unit"] for one in whole["units"] if one["end"] is None and one["unit"] in failed | passed]:
        raise Refused(f"{other[0]} has no end, and what the checker says of it finds no place")
    notes = carry(old, whole) if old else []
    notes += searched(whole, units)
    out.mkdir(parents=True, exist_ok=True)
    marks = {units[one["unit"]] / "shown.json": {"format": SHOWN, "unit": one["unit"]} for one in whole["units"]
             if one["report"] == "there" and one["second"] == "missing"}  # in place before the list is
    put({path: mark for path, mark in marks.items() if not path.exists()} | {out / "list.json": whole, out / "list.md": readable(whole)})
    return whole, notes


# ---- what is still open ------------------------------------------------------------------------------------------------

def worded(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def closed(value: object) -> str:
    """What keeps a fault from being closed, or nothing."""
    if value is None:
        return "not closed"
    if not isinstance(value, dict) or set(value) not in ({"commit", "test"}, {"commit", "walk"}, {"owner"}) or not all(map(worded, value.values())):
        return "`closed` needs `commit` with `test` or `walk`, or `owner`"
    if "owner" in value:
        return ""
    if not re.fullmatch("[0-9a-f]{7,40}", value["commit"]) or subprocess.run(
            ["git", "-C", str(check.ROOT), "cat-file", "-e", value["commit"] + "^{commit}"], capture_output=True).returncode:
        return "`commit` is no commit of this checkout"
    if "test" in value:
        place, named_one, name = value["test"].split()[0].partition("::")
        path = Path(place)
        if path.is_absolute() or ".." in path.parts or not (check.ROOT / path).is_file():
            return "the test is not in this checkout"
        text = (check.ROOT / path).read_text(encoding="utf-8", errors="replace")
        if not TESTS.fullmatch(path.as_posix()) and not (path.suffix == ".rs" and "#[test]" in text):
            return "`test` names a file that is no test"
        if named_one and not all(re.fullmatch(r"\w+", one) and re.search(rf"\b{one}\b", text) for one in re.split(r"::|\.", name)):
            return "the test is not in that file"
    return ""


def waived(value: object) -> str:
    """What keeps something missing from being closed, or nothing."""
    return closed(value) or ("" if "owner" in value else "it needs the owner's word")


def chosen(value: object) -> str:
    if value is None:
        return "nobody has chosen"
    fits = isinstance(value, dict) and set(value) == {"is", "by"} and value["is"] in CHOICES and worded(value["by"])
    return "" if fits else f"`choice` needs `is`, one of {', '.join(CHOICES)}, and `by`, whose word it is"


def named_clause(value: object) -> str:
    """What keeps the clause of a change from being named, or nothing."""
    if value is None:
        return "no clause is named"
    return "" if isinstance(value, str) and CLAUSES.fullmatch(value) else "`clause` is `none` or names clauses as in ADR-D03.16"


def still_open(whole: dict) -> list[str]:
    """Every row that keeps this list from being done, by its id."""
    found, done = [], set()
    for row in whole["rows"]:
        broken = row["by"] not in READERS or "expected" in row  # and no change to the design
        kind = "fault" if broken or row["gives_up"] else "suggestion"
        why = ["its kind is not the one that its report gives it"] if row["kind"] != kind else [
            closed(row.get("closed")) if kind == "fault" else chosen(row.get("choice")), "" if broken else named_clause(row.get("clause"))]
        found += [f"{row['id']}: {'; '.join(filter(None, why))}"] if any(why) else []
        done |= {row["unit"]} if row["by"] == "driver" and row["end"].partition(":")[0] not in ASKED else set()
    for row in whole["missing"]:
        gone, kind = row.get("gathered") is False, row["id"].rpartition(".")[2]
        if gone and here(row, whole) or kind == "no-report" and (row["unit"] in done or row["why"] == UNASKED):
            continue  # it has come, or nobody was asked for it; after an end of the run's own that end is a row
        if why := "`gather` takes it with --passed or --failed" if kind == "no-verdict" and not gone else waived(row["closed"]):
            found.append(f"{row['id']}: {row['why']}; {'it was not gathered again; ' * gone}{why}")
    for one in whole["units"]:
        found += [f"{one['unit']}: rows are gone from `{part}`; gather once more" for part in ("rows", "keep") if one[part] != sum(row["unit"] == one["unit"] for row in whole[part])]
    found += [f"{one['unit']}: the solver's list is held back; gather once more" for one in whole["units"] if one["report"] == "held back" and not any(
        row["unit"] == one["unit"] and row["id"].endswith(HELD) and waived(row["closed"]) for row in whole["missing"])]
    if not whole["units"] or {row["unit"] for part in ("rows", "keep") for row in whole[part]} - {one["unit"] for one in whole["units"]}:
        found.append("units are gone from the list; gather once more")
    return found


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="feel.py", description="From the reports on the feel to one list.")
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("take")
    one.add_argument("file", type=Path)
    one.add_argument("unit", type=Path)
    one = commands.add_parser("gather")
    one.add_argument("run", type=Path)
    one.add_argument("--out", type=Path, required=True)
    one.add_argument("--failed", action="append", default=[], metavar="UNIT")
    one.add_argument("--passed", action="append", default=[], metavar="UNIT")
    commands.add_parser("check").add_argument("list", type=Path)
    given = parser.parse_args(argv)
    try:
        if given.command == "take":
            print(take(given.file, given.unit))
        elif given.command == "gather":
            whole, notes = gather(given.run, given.out, set(given.failed), set(given.passed))
            lacks = [row for row in whole["missing"] if row.get("gathered") is not False]
            print(f"{len(whole['units'])} units of {whole['run']}: {len(whole['rows'])} rows, {len(whole['keep'])} to keep, {len(lacks)} missing")
            print("\n".join([*(f"{row['id']}: {row['why']}" for row in lacks), *notes]))
        else:
            whole = load(given.list)
            if rows := still_open(whole):
                print("\n".join(rows))
                return 1
            faults = sum(row["kind"] == "fault" for row in whole["rows"])
            rest = len(whole["rows"]) - faults
            print(f"nothing is open: {faults} fault{'s are' * (faults != 1) or ' is'} closed, and {rest} suggestion{'s have their' * (rest != 1) or ' has its'} choice")
    except Exception as error:
        print(str(error) if isinstance(error, Refused) else fault(error), file=sys.stderr)
        return 2 if given.command == "gather" else 1
    return 0
