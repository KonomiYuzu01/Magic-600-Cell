"""Build stage 3's scenario catalogue from the command table, the accepted ADRs and one rules file.

    python -B tools/stage3/build_scenarios.py            write the catalogue and its reader's page
    python -B tools/stage3/build_scenarios.py --check    write nothing; exit 1 if either is missing or out of date
    python -B tools/stage3/build_scenarios.py --gaps     list what no window script, test or journey names and the ledger
                                                         gives no reason for; exit 1 while anything is left

What a command does in a context is taken from tools/stage3/scenario_rules.json and nowhere else. A command that no rule
covers, a rule that covers nothing, and a source or an error code that no document holds each stop the build. The
catalogue says what should happen; nothing here has run the program.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
PROGRESS = "docs/progress/1.0/"
ADR = "docs/architecture/1.0/design/adr/"
TABLE = PROGRESS + "command-table.json"
RULES = "tools/stage3/scenario_rules.json"
CATALOGUE = PROGRESS + "stage3-scenarios.json"
PAGE = PROGRESS + "stage3-scenarios.md"
SCHEMA = PROGRESS + "stage3-scenarios.schema.json"
JOURNEYS = PROGRESS + "stage3-journeys.json"  # written in stage 3 by the scenario writer; --gaps reads it when it exists
LEDGER = PROGRESS + "stage3-ledger.json"  # the integrator's; its list `without_check` holds {item, reason, by}
ERRORS = "docs/architecture/1.0/language/architecture/13-errors.md"
FORMAT = "magic600-stage3-scenarios/1"
# The eight contexts of docs/progress/1.0/stage3-packages.md. The rules file has to hold exactly these, in this order.
CONTEXTS = ("standard", "jumble_off", "jumble_on", "no_solve", "read_only", "preview_open", "program_running", "safe_mode")
OUTCOMES = ("completes", "refused", "depends", "unstated")
MATCH_FIELDS = {"id", "kind", "lane", "undo", "gate", "action_guard", "repeat", "job", "slot_map", "puzzle", "argued"}
# Where a clause such as KN5.6 or LI.10 is defined, as "**KN5.6 [B]**".
CLAUSE_FILES = ("docs/architecture/1.0/language/architecture/*.md", PROGRESS + "layer-interfaces.md",
                PROGRESS + "jumbling-interfaces.md", PROGRESS + "command-table.md")
CLAUSE = re.compile(r"\*\*([A-Z]{2,3}\d?\.\d+) \[")
CODE = re.compile(r"\b(?:KN|LG|LB|EV|PS)\d:[a-z_]+\.[a-z_]+")
ADR_ITEM = re.compile(r"^- \*\*(ADR-D0[123]\.\d+)\b", re.M)
ADR_FILES = ("ADR-D01-design-system.md", "ADR-D01-rev4-solving-surface.md", "ADR-D01-rev5-documents.md",
             "ADR-D02-jumble-research.md", "ADR-D03-canvas-ui-ux.md")
# The build frameworks' rows. ADR-D02's framework has one row per item of the record; ADR-D03's has rows of its own.
D02_FRAMEWORK = PROGRESS + "adr-d02-build-framework.md"
D03_FRAMEWORK = PROGRESS + "adr-d03-build-framework.md"
D03_ROWS = PROGRESS + "adr-d03-a1-gap-list.md"
D02_ROW = re.compile(r"^\| \.(\d+) \| ([^|]+?) \|", re.M)
D03_ROW = re.compile(r"^\| (D03-[A-Z]-\d+) \|", re.M)
D03_MAP = re.compile(r"^\| (D03-[A-Z]-\d+) \| (In|Part|Test|Out) \| ([^|]*?) \|", re.M)


class BuildError(Exception):
    """The catalogue cannot be built; the message says what to mend."""


def read(path: str) -> str:
    return (ROOT / path).read_text(encoding="utf-8")


def load(path: str) -> dict:
    return json.loads(read(path))


# --- What a source may be ---------------------------------------------------------------------------------------------

def known_sources() -> dict[str, set[str]]:
    clauses: set[str] = set()
    for pattern in CLAUSE_FILES:
        for path in sorted(ROOT.glob(pattern)):
            clauses.update(CLAUSE.findall(path.read_text(encoding="utf-8")))
    codes = set()
    for line in read(ERRORS).splitlines():
        cells = line.split("|")
        if len(cells) > 3 and cells[2].strip() in ("refusal", "stop", "freeze") and "Retired" not in cells[3]:
            codes.update(CODE.findall(cells[1]))
    return {"clauses": clauses, "codes": codes, "adr": {item for name in ADR_FILES for item in ADR_ITEM.findall(read(ADR + name))}}


def check_source(source: str, known: dict[str, set[str]], rows: dict[str, dict]) -> bool:
    if source.startswith("table:"):
        return bool((rows.get(source[6:]) or {}).get("note"))
    if source.startswith("code:"):
        return source[5:] in known["codes"]
    if source.startswith("ADR-"):
        return source in known["adr"]
    if "/" in source:
        return (ROOT / source.partition("#")[0]).is_file()
    return source in known["clauses"]


# --- Matching ---------------------------------------------------------------------------------------------------------

def fits(row: dict, match: dict) -> bool:
    for field, wanted in match.items():
        if field == "id":
            if not any(row["id"] == w or (w.endswith("*") and row["id"].startswith(w[:-1])) for w in wanted):
                return False
        elif field == "gate":
            if not set(wanted) & set(row["gates"]):
                return False
        elif field == "argued":
            if (row.get("argument") not in (None, "none", "")) not in wanted:
                return False
        elif row.get(field) not in wanted:
            return False
    return True


def covers(row: dict, rule: dict) -> bool:
    return fits(row, rule["match"]) and not ("except" in rule and fits(row, rule["except"]))


def chain(context: dict, contexts: dict[str, dict]) -> list[dict]:
    """The context, then the one whose rules it goes on with, and so on."""
    found = [context]
    while "as" in found[-1]:
        base = contexts.get(found[-1]["as"])
        if base is None or base in found:
            raise BuildError(f"context {found[-1]['id']}: `as` names {found[-1]['as']!r}, which is no other context")
        found.append(base)
    return found


# --- The rules file ---------------------------------------------------------------------------------------------------

def check_rules(rules: dict, table: dict) -> list[str]:
    """Everything wrong with the rules file itself, before any scenario is built."""
    known, rows = known_sources(), {row["id"]: row for row in table["commands"]}
    questions = {question["id"] for question in rules["questions"]}
    wrong: list[str] = []
    ids = tuple(context["id"] for context in rules["contexts"])
    if ids != CONTEXTS:
        wrong.append(f"the contexts are {', '.join(ids)}; they have to be {', '.join(CONTEXTS)}")
    wrong.extend(f"{row['id']}: the rules name no terminal for the kind {row['kind']!r}" for row in table["commands"]
                 if row["kind"] not in rules["terminals"])
    asked: set[str] = set()

    def check(where: str, rule: dict, lists: bool) -> None:
        for part in ("match", "except"):
            for field, values in rule.get(part, {}).items():
                if field not in MATCH_FIELDS:
                    wrong.append(f"{where}: {part} names {field!r}, which is no field to match")
                if lists and field == "id":
                    wrong.extend(f"{where}: no command is called {value!r}" for value in values
                                 if not any(fits(row, {"id": [value]}) for row in table["commands"]))
        if "ask" in rule:
            asked.add(rule["ask"])
            if rule["ask"] not in questions:
                wrong.append(f"{where}: asks {rule['ask']!r}, which is no question")
            if not {"expect", "says", "sources"} & set(rule):
                return
            if rule.get("codes") != [] and rule.get("expect") != "completes":
                wrong.append(f"{where}: a rule that states a refusal asks only for its code, with an empty `codes`")
        elif rule.get("codes") == []:
            wrong.append(f"{where}: no document names the code, so the rule has to ask for it")
        if not rule.get("sources") or not rule.get("says"):
            wrong.append(f"{where}: a stated outcome needs `says` and `sources`")
        wrong.extend(f"{where}: no document holds the source {source!r}" for source in rule.get("sources", [])
                     if not check_source(source, known, rows))
        wrong.extend(f"{where}: chapter 13 has no code {code}" for code in
                     sorted({*rule.get("codes", []), *CODE.findall(rule.get("says", ""))} - known["codes"]))

    check("always", dict(rules["always"], match={}), False)
    for context in rules["contexts"]:
        if "as" in context:
            check(f"{context['id']}/as", {"match": {}, "says": context.get("as_says"),
                                          "sources": context.get("as_sources", [])}, False)
        for rule in context["outcomes"]:
            where = f"{context['id']}/{rule['id']}"
            check(where, rule, True)
            if rule.get("expect", "completes" if "ask" in rule else None) not in OUTCOMES[:3]:
                wrong.append(f"{where}: `expect` is {rule.get('expect')!r}")
            if rule.get("expect") in ("refused", "depends") and "codes" not in rule:
                wrong.append(f"{where}: a refusal lists its codes; the list is empty when no document names one")
        for rule in context.get("effects", []):
            check(f"{context['id']}/effect {rule['id']}", rule, True)
    for part in ("row_checks", "read_checks"):
        for rule in rules[part]:
            check(f"{part}/{rule['id']}", rule, part == "row_checks")
    for name, group in [("questions", rules["questions"]), ("row_checks", rules["row_checks"]),
                        ("read_checks", rules["read_checks"])] + [
                           (f"{c['id']} {part}", c.get(part, [])) for c in rules["contexts"] for part in ("outcomes", "effects")]:
        wrong.extend(f"{name}: the id {key!r} stands twice" for key, n in Counter(r["id"] for r in group).items() if n > 1)
    wrong.extend(f"question {name!r} is asked by no rule" for name in sorted(questions - asked))
    return wrong


# --- The catalogue ----------------------------------------------------------------------------------------------------

def context_scenarios(rules: dict, table: dict) -> list[dict]:
    contexts = {context["id"]: context for context in rules["contexts"]}
    used: set[tuple[str, str]] = set()
    scenarios, missing = [], []
    for context in rules["contexts"]:
        for row in table["commands"]:
            found = next(((owner, rule) for owner in chain(context, contexts) for rule in owner["outcomes"]
                          if fits(row, rule["match"])), None)
            if found is None:
                missing.append(f"{context['id']}: no rule covers {row['id']}")
                continue
            owner, rule = found
            used.add((owner["id"], rule["id"]))
            scenario = {"id": f"{context['id']}/{row['id']}", "context": context["id"], "command": row["id"],
                        "expect": rule.get("expect", "unstated"), "rule": f"{owner['id']}/{rule['id']}"}
            if scenario["expect"] in ("completes", "depends"):
                scenario["terminal"] = rule.get("terminal", rules["terminals"][row["kind"]])
            if rule.get("codes"):
                scenario["codes"] = rule["codes"]
            asks = [rule["ask"]] if "ask" in rule else []
            if "effects" in context:
                effect = next((e for e in context["effects"] if fits(row, e["match"])), None)
                if effect is None:
                    missing.append(f"{context['id']}: no effect covers {row['id']}")
                    continue
                used.add((context["id"], "effect " + effect["id"]))
                scenario["effect"] = f"{context['id']}/{effect['id']}"
                asks += [effect["ask"]] if "ask" in effect else []
            if asks:
                scenario["asks"] = asks
            scenarios.append(scenario)
    missing.extend(f"{context['id']}/{prefix}{rule['id']} covers no command: a rule above it takes them all, or its match is wrong"
                   for context in rules["contexts"] for prefix, part in (("", "outcomes"), ("effect ", "effects"))
                   for rule in context.get(part, []) if (context["id"], prefix + rule["id"]) not in used)
    if missing:
        raise BuildError("\n".join(missing))
    return scenarios


def row_scenarios(checks: list[dict], rows: list[dict], what: str) -> list[dict]:
    scenarios = []
    for check in checks:
        found = [row for row in rows if covers(row, check)]
        if not found:
            raise BuildError(f"{what} check {check['id']} covers nothing")
        scenarios += [{"id": f"{row['id']}#{check['id']}", what: row["id"], "check": check["id"],
                       **({"asks": [check["ask"]]} if "ask" in check else {})} for row in found]
    order = {row["id"]: n for n, row in enumerate(rows)}
    scenarios.sort(key=lambda s: order[s[what]])
    bare = [row["id"] for row in rows if row["id"] not in {s[what] for s in scenarios}]
    if bare:
        raise BuildError(f"no {what} check covers {', '.join(bare)}")
    return scenarios


def items() -> list[dict]:
    """One entry for every item of the accepted design ADRs and for every row of their build frameworks."""
    first: dict[str, str] = {}  # a later revision of ADR-D01 amends items under their old numbers
    for name in ADR_FILES:
        for item in ADR_ITEM.findall(read(ADR + name)):
            first.setdefault(item, ADR + name)
    found = [{"id": item, "source": source} for item, source in first.items()]
    found += [{"id": f"D02-ITEM-{number}", "source": D02_FRAMEWORK, "step": step}
              for number, step in D02_ROW.findall(section(D02_FRAMEWORK, "## 4. Item map"))]
    mapped = {row: (part, step) for row, part, step in D03_MAP.findall(section(D03_FRAMEWORK, "## 4. Item map"))}
    rows = list(dict.fromkeys(D03_ROW.findall(read(D03_ROWS))))
    if set(mapped) - set(rows):
        raise BuildError(f"{D03_ROWS} lacks {', '.join(sorted(set(mapped) - set(rows)))}")
    for row in rows:
        entry = {"id": row, "source": D03_ROWS}
        if row in mapped:
            entry["part"] = mapped[row][0]
            if mapped[row][1]:
                entry["step"] = mapped[row][1]
        found.append(entry)
    twice = [key for key, n in Counter(entry["id"] for entry in found).items() if n > 1]
    if twice:
        raise BuildError(f"these items stand twice: {', '.join(twice)}")
    for name in ("ADR-D01", "ADR-D02", "ADR-D03"):
        numbers = sorted(int(e["id"].split(".")[1]) for e in found if e["id"].startswith(name + "."))
        if numbers != list(range(1, len(numbers) + 1)):
            raise BuildError(f"{name}: the items found are not numbered 1 to {len(numbers)}")
    return found


def section(path: str, heading: str) -> str:
    text = read(path)
    if f"\n{heading}\n" not in text:
        raise BuildError(f"{path} has no section {heading!r}")
    return re.split(r"\n## ", text.split(f"\n{heading}\n", 1)[1], maxsplit=1)[0]


def build(rules: dict | None = None, table: dict | None = None) -> dict:
    rules, table = rules or load(RULES), table or load(TABLE)
    wrong = check_rules(rules, table)
    if wrong:
        raise BuildError("\n".join(wrong))
    commands = context_scenarios(rules, table)
    for part in ("services", "kernel_rows"):
        if not table[part]:
            raise BuildError(f"the command table has no {part}")
    engine = [{"id": row["id"], "part": part, "clauses": row["clauses"]} for part in ("services", "kernel_rows")
              for row in table[part]]
    row_checks = row_scenarios(rules["row_checks"], table["commands"], "command")
    read_checks = row_scenarios(rules["read_checks"], table["reads"]["rows"], "read")
    asked = Counter(ask for s in commands + row_checks + read_checks for ask in s.get("asks", []))
    contexts = []
    for context in rules["contexts"]:
        contexts.append({key: context[key] for key in ("id", "title", "setup", "as", "as_says", "as_sources") if key in context})
    return {
        "format": FORMAT,
        "built_by": "tools/stage3/build_scenarios.py",
        "command_table": {"path": TABLE, "sha256": hashlib.sha256((ROOT / TABLE).read_bytes()).hexdigest()},
        "always": rules["always"],
        "contexts": contexts,
        "rules": {f"{context['id']}/{rule['id']}": {k: rule[k] for k in ("says", "sources", "ask") if k in rule}
                  for context in rules["contexts"] for rule in context["outcomes"]},
        "effects": {f"{context['id']}/{rule['id']}": {k: rule[k] for k in ("says", "sources", "ask") if k in rule}
                    for context in rules["contexts"] for rule in context.get("effects", [])},
        "questions": {q["id"]: {**{k: q[k] for k in ("asks", "see", "proposal") if k in q}, "scenarios": asked[q["id"]]}
                      for q in rules["questions"]},
        "row_checks": {c["id"]: {k: c[k] for k in ("says", "codes", "sources", "ask") if k in c} for c in rules["row_checks"]},
        "read_checks": {c["id"]: {k: c[k] for k in ("says", "codes", "sources", "ask") if k in c} for c in rules["read_checks"]},
        "command_scenarios": commands,
        "row_scenarios": row_checks,
        "read_scenarios": read_checks,
        "engine_rows": engine,
        "items": items(),
    }


# --- Writing ----------------------------------------------------------------------------------------------------------

def dump(catalogue: dict) -> str:
    """JSON with one line for each entry of a list or a table, so that a change shows as the lines it changes."""
    one = lambda value: json.dumps(value, ensure_ascii=False)  # noqa: E731
    parts = []
    for key, value in catalogue.items():
        if isinstance(value, list):
            parts.append(f"{one(key)}: [\n" + ",\n".join(f"  {one(v)}" for v in value) + "\n ]")
        elif isinstance(value, dict) and all(isinstance(v, dict) for v in value.values()):
            parts.append(f"{one(key)}: {{\n" + ",\n".join(f"  {one(k)}: {one(v)}" for k, v in value.items()) + "\n }")
        else:
            parts.append(f"{one(key)}: {one(value)}")
    return "{\n " + ",\n ".join(parts) + "\n}\n"


def table_of(header: list[str], rows: list[list]) -> str:
    line = lambda cells: "| " + " | ".join(str(cell).replace("|", "\\|") for cell in cells) + " |"  # noqa: E731
    return "\n".join([line(header), line(["---"] * len(header)), *(line(row) for row in rows)])


def page(catalogue: dict) -> str:
    commands, questions = catalogue["command_scenarios"], catalogue["questions"]
    outcome = Counter((s["context"], s["expect"]) for s in commands)
    open_part = Counter(s["context"] for s in commands if s["expect"] != "unstated" and s.get("asks"))
    where = {name: Counter(s.get("context", "row checks") for s in commands + catalogue["row_scenarios"] if name in s.get("asks", []))
             for name in questions}
    waiting = sum(1 for s in commands if s.get("asks")), sum(1 for s in catalogue["row_scenarios"] if s.get("asks"))
    used = Counter(s["check"] for s in catalogue["row_scenarios"])
    reads = Counter(s["check"] for s in catalogue["read_scenarios"])
    rows = len({s["command"] for s in commands})
    sources = Counter(i["id"].rsplit(".", 1)[0] if i["id"].startswith("ADR") else i["id"][:3] + " rows" for i in catalogue["items"])
    return f"""# Stage 3 scenario catalogue

Built by `{catalogue['built_by']}`; do not edit this page by hand. The catalogue itself is
[stage3-scenarios.json](stage3-scenarios.json), its form is [stage3-scenarios.schema.json](stage3-scenarios.schema.json),
and what it says about each command comes from [scenario_rules.json](../../../tools/stage3/scenario_rules.json). The work
that uses it is in [stage3-packages.md](stage3-packages.md).

The catalogue says what should happen. It holds no result: no scenario in it has been run.

## What it holds

{table_of(["Part", "Entries", "What an entry is"], [
    ["`command_scenarios`", len(commands), f"One of the {rows} commands in one of the {len(catalogue['contexts'])} contexts, with the expected outcome"],
    ["`row_scenarios`", len(catalogue['row_scenarios']), "One check of one command that its own row in the command table calls for"],
    ["`read_scenarios`", len(catalogue['read_scenarios']), "One check of one of a program's reads"],
    ["`engine_rows`", len(catalogue['engine_rows']), "A service or kernel row of the command table. It has no control on the screen; the Rust tests in the full regression cover it"],
    ["`items`", len(catalogue['items']), "An item of ADR-D01, ADR-D02 or ADR-D03, or a row of a build framework: " + ", ".join(f"{n} {name}" for name, n in sources.items()) + ". Each needs at least one check"],
])}

An entry names its rule, and `rules`, `effects`, `row_checks` and `read_checks` hold each rule once, with its text and
its sources. A source is a clause (`KN5.6`), an ADR item, the note on a row of the command table (`table:session.reset`),
an error code of chapter 13 (`code:...`) or a file. Words after a `#` stand in the line of the file that decides; if the
file is code, they show what the program does today. Such a rule guards the behaviour against a change; no document has asked for it.

- `completes`: the command ends with the receipt in `terminal`.
- `refused`: it is refused with one of `codes` and changes nothing.
- `depends`: the rule's text says when it does which.
- `unstated`: neither the command table nor an accepted ADR says. `asks` names the question.
- `effect` (two contexts): what becomes of the open preview or of the running program.

{catalogue['always']['says']}

## Expected outcomes by context

{table_of(["Context", *OUTCOMES, "Stated, with an open part"], [
    [f"`{c['id']}`", *(outcome[c['id'], o] for o in OUTCOMES), open_part[c['id']]] for c in catalogue['contexts']])}

How to set each context up:

{table_of(["Context", "Set-up"], [[f"`{c['id']}`", c['setup']] for c in catalogue['contexts']])}

## Questions for the integrator

{waiting[0]} of the {len(commands)} command scenarios and {waiting[1]} of the {len(catalogue['row_scenarios'])} row checks wait for one of these {len(questions)} answers. None has
been guessed.
"See" names what bears on the question without settling it. A proposal is nobody's decision: no rule states it, and no
scenario is judged by it.

{table_of(["Question", "Scenarios", "Contexts", "What is asked", "See", "Proposal"], [
    [f"`{name}`", q['scenarios'], ", ".join(f"{c} {n}" for c, n in where[name].items()), q['asks'], q['see'], q.get('proposal', '')]
    for name, q in questions.items()])}

To answer one, edit `tools/stage3/scenario_rules.json`: in every rule that asks it, put `expect`, `says` and `sources` in
the place of `ask`, delete the question, and build again. The source is the clause, ADR item or decision page that settles
it, so an answer that stands nowhere needs its decision page first.

## Checks of a command's own row

{table_of(["Check", "Commands", "What has to hold", "Code"], [
    [f"`{name}`", used[name], c.get('says', "Open: `" + c.get('ask', "") + "`"), ", ".join(f"`{code}`" for code in c.get('codes', []))]
    for name, c in catalogue['row_checks'].items()])}

## Checks of a program's reads

{table_of(["Check", "Reads", "What has to hold", "Code"], [
    [f"`{name}`", reads[name], c['says'], ", ".join(f"`{code}`" for code in c.get('codes', []))]
    for name, c in catalogue['read_checks'].items()])}

## Building it again

```bash
python -B tools/stage3/build_scenarios.py
python -B tests/test_stage3_scenarios.py
```

Build it after every change to the command table. The build stops when a command has no rule in a context, when a rule
covers no command, and when a source or a code stands in no document. A new command can fall under a general rule: read
its eight new lines in the diff, above all the one for `jumble_on`, where a new retained tool needs a rule of its own.

`--gaps` lists the items that no window script, sitting row, test or journey names and that have no reason in the ledger's
list `without_check`. The scenario writer starts from that list, and the command exits 1 until it is empty.
"""


# --- Gaps -------------------------------------------------------------------------------------------------------------

def reasons(catalogue: dict) -> set[str]:
    """The items that have no check for a reason, which the ledger names with who decided it."""
    if not (ROOT / LEDGER).is_file():
        return set()
    ids, given = {item["id"] for item in catalogue["items"]}, set()
    for row in json.loads(read(LEDGER)).get("without_check", []):
        name = row.get("item")
        if name not in ids or name in given:
            raise BuildError(f"{LEDGER}: without_check names {name!r}, which is " + ("there twice" if name in given else "no item"))
        if not all(str(row.get(field) or "").strip() for field in ("reason", "by")):
            raise BuildError(f"{LEDGER}: {name} needs a reason and who decided it")
        given.add(name)
    return given


def gaps(catalogue: dict) -> list[str]:
    """A headline, and the items that no window script, sitting row, test or journey names and that have no reason in the
    ledger. A mention is a lead, not proof of a check."""
    texts = {"window script": [p.read_text(encoding="utf-8") for p in sorted((ROOT / "renderer/shell/d02_scripts").glob("*.json"))]
             + [p.read_text(encoding="utf-8") for p in sorted((ROOT / "renderer/shell").glob("d0[23]_*.py"))],
             "sitting row": [read("tools/perf/d03/rows.json")],
             "test": [p.read_text(encoding="utf-8") for p in sorted((ROOT / "tests").glob("test_*.py"))]
             + [p.read_text(encoding="utf-8") for p in sorted((ROOT / "tools/looklab/tests").glob("*.cs"))]}
    if (ROOT / JOURNEYS).is_file():
        texts["journey"] = [read(JOURNEYS)]
    named = {kind: mentions("\n".join(found)) for kind, found in texts.items()}
    lines, bare, excused = [], 0, reasons(catalogue)
    for item in catalogue["items"]:
        if item["id"] in excused:
            continue
        key = item["id"].replace("D02-ITEM-", "ADR-D02.")
        kinds = [kind for kind, ids in named.items() if key in ids]
        if not kinds:
            bare += 1
            lines.append(f"{item['id']}  {item['source']}" + (f"  step {item['step']}" if "step" in item else ""))
    return [f"{bare} of {len(catalogue['items'])} items are named by no {', '.join(texts)}; {len(excused)} have a reason in the ledger:", *lines]


def mentions(text: str) -> set[str]:
    """ADR items and framework rows named in the text; "ADR-D01.76, .77 and .78" names three, "D03-F-03, F-04" two."""
    found = set(re.findall(r"D03-[A-Z]-\d+", text))
    for record, run in re.findall(r"(ADR-D0[123])((?:(?:,|;| and| to)? ?\.\d+)+)", text):
        found.update(f"{record}.{number}" for number in re.findall(r"\.(\d+)", run))
    for run in re.findall(r"D03-[A-Z]-\d+((?:, [A-Z]-\d+)+)", text):
        found.update(f"D03-{row}" for row in re.findall(r"[A-Z]-\d+", run))
    return found


def moved(rules: dict | None = None) -> list[str]:
    """The sources whose words are gone from their file, `path#words`: the code has changed, and a reader has to look whether
    the rule still holds. It does not stop the build, since the player judges what the program does."""
    named = set()

    def walk(value) -> None:
        if isinstance(value, dict):
            named.update(value.get("sources", []) + value.get("as_sources", []))
        for part in value.values() if isinstance(value, dict) else value if isinstance(value, list) else ():
            walk(part)

    walk(rules or load(RULES))
    files = [source.partition("#") for source in sorted(named) if "#" in source]
    return [f"{path}#{words}" for path, _, words in files if words not in read(path)]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 if the catalogue or its page is out of date")
    parser.add_argument("--gaps", action="store_true", help="list the items that nothing names and that have no reason in the ledger; exit 1 while one is left")
    args = parser.parse_args(argv)
    try:
        catalogue = build()
        left = gaps(catalogue) if args.gaps else []
    except BuildError as error:
        print(f"build_scenarios: the catalogue cannot be built\n{error}", file=sys.stderr)
        return 1
    if args.gaps:
        print("\n".join(left))
        return 1 if len(left) > 1 else 0
    for source in moved():
        print(f"build_scenarios: these words are gone; read the rules that name them again: {source}", file=sys.stderr)
    files = {CATALOGUE: dump(catalogue), PAGE: page(catalogue)}
    if args.check:
        stale = [path for path, text in files.items()
                 if not (ROOT / path).is_file() or (ROOT / path).read_bytes() != text.encode("utf-8")]
        for path in stale:
            print(f"build_scenarios: {path} is out of date; run python -B tools/stage3/build_scenarios.py", file=sys.stderr)
        return 1 if stale else 0
    for path, text in files.items():
        (ROOT / path).write_bytes(text.encode("utf-8"))
    print(f"build_scenarios: {len(catalogue['command_scenarios'])} command scenarios, {len(catalogue['row_scenarios'])} row "
          f"checks, {len(catalogue['read_scenarios'])} read checks, {len(catalogue['items'])} items")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
