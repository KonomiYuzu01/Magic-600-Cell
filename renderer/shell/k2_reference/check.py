"""K2's solver-agent benchmark: checks the tasks and their reference scripts, and says what each script waits for.

tasks.json holds the tasks M1 to M11. scripts/ holds one reference script for each, B1 to B11: they are the solutions, so
no solver agent may ever read them. `solver_view` is all that a solver sees of its task.

A script is a list of steps. A step is one of three things: a `command` of the command table with its `arguments` by
name, an `act` that no command row names, or a `type` of an operand's text. An argument is one of:

- {"operand": NAME}: an operand of the script. `given_by` says whose it is: `brief` when the task names it to the
  solver, `script` when the reference chose it in the solver's place (a solution), `fixture` when the start state holds it.
- {"from": "STEP.RESULT"}: a result that an earlier step `gives`; with "pick", one row of a list: `last`, or an operand.
- {"value": V}: a word of a closed vocabulary. Any other literal belongs in the operands, where the leak test reads it.
- {"free": TEXT}: a display value that the player binds at sealing.
- {"program": WHAT}: a value that the program supplies beside the solver's act, never a target or a choice.

A UserActionToken is never written: the solver's act makes it (as the layer's own check of names leaves it out).
`expect` holds the outcome, the state after the step, and for each history its undo and its redo target after the step.
The checker plays the histories by the command's undo class and compares. `mark` is the benchmark text's: ok, S (engine
code without its route), R (a table row without code), D (a draft row), 0 (no row), - (the text gives none); `needs` is
the package that brings what is missing. `disagrees` says where the text and the source differ; the text is kept.

    python -B renderer/shell/k2_reference/check.py

prints each script's waiting list and exits with 1 when anything is wrong. It calls no model and opens no window.
Standard library only.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
TABLE = ROOT / "docs" / "progress" / "1.0" / "command-table.json"
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"
DRAFTS = (DESIGN / "command-rows-d02.json", DESIGN / "command-rows-d03.json")
KEYMAP = DESIGN / "keymap.json"

TASKS_FORMAT = "m600-k2-tasks/1"
SCRIPT_FORMAT = "m600-k2-script/1"
TASK_COUNT = 11
LEVELS = ("newcomer", "practitioner", "solver", "expert", "researcher")
# All that a solver sees of its task (benchmark, C.3). `named` holds the names that the generator gives beside the brief.
SOLVER_FIELDS = ("level", "brief", "named", "limits")
PACKAGES = tuple([f"P{n}" for n in range(11)] + [f"C{n}" for n in range(1, 6)])
MARKS = ("ok", "S", "R", "D", "0", "-")
OUTCOMES = ("done", "refused", "cancelled")
UNDO = ("journal", "workspace", "layout", "none")

# The arguments of the draft rows: their notes give them in words only.
DRAFT_ARGUMENTS = {
    "setup.search": {}, "setup.row.use": {"row": "SetupRow"}, "jumble.cap.name": {"cap": "CapId"},
    "jumble.repair.focus": {"row": "RepairRow"}, "jumble.repair.stage": {"row": "RepairRow"},
    "view.committed": {"view": "ViewId"},
}
# What the program may supply beside the solver's act, with its type.
PROGRAM = {
    "hint": ("ActionHint",), "revision": ("RevisionRef",), "snapshot": ("StateRef",),
    "chunk": ("PositiveNat", "PositiveNat<letters>"), "fields": ("Set<PrefixField>",), "session": ("SessionRef",),
    "present state": ("FixtureRef",), "practice session": ("PracticeSessionRef",), "focus": ("TermOrCommandId",),
    "new view": ("ViewId",),
}
FREE = ("DisplayRotation", "DisplayScale", "DensityPresetId")
# Types that take another type's value: a canonical object is a piece, a place or a cell; a check reads the file that a
# FileRef names; the editor runs an exported command and its proposal is the draft; a History entry is a view's source.
ACCEPTS = {"CanonicalObjectRef": ("PieceId", "PositionId", "CellId"), "FileDigestRef": ("FileRef",),
           "ResolvedDraftRef": ("ExportedCommand",), "ViewSourceRef": ("JournalEntry",)}
# A target is a thing the task names; a choice is a thing the solver picks. The program supplies neither (G6).
TARGETS = ("PieceId", "PositionId", "OrbitId", "CellId", "CanonicalObjectRef")
TARGET_ARGUMENTS = (("jumble.cap.name", "cap"), ("jumble.repair.list", "cap"), ("structure.layer", "layer"))
CHOICES = ("CapId", "ExactRotationRef", "PinnedMenuLetter", "MacroRevisionRef", "WordRef", "ResolvedDraftRef", "SetupRow",
           "RepairRow", "List<(CapId,PinnedMenuLetter)>")
STEP_FIELDS = {"id", "in", "command", "act", "type", "key", "on", "mark", "needs", "arguments", "omits", "answer", "undo",
               "gives", "expect", "note", "disagrees"}


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


class Table:
    """The command table's rows, the draft rows that it lacks, and the frozen design's key bindings."""

    def __init__(self) -> None:
        self.rows = {row["id"]: row for row in load(TABLE)["commands"]}
        self.drafts = {row["id"] for path in DRAFTS for row in load(path)["commands"]}
        self.keys = {(row["key"], row["command"]) for row in load(KEYMAP)["bindings"]}


def words(ty: str) -> list[str] | None:
    """The words of a type that is a choice of words, such as `draft | source` or `A|B`, and None for any other type."""
    parts = [part.strip() for part in ty.removesuffix("?").split("|")]
    return parts if len(parts) > 1 and all(re.fullmatch(r"[a-z_]+|[A-Z]", part) for part in parts) else None


def closed(ty: str, value: object) -> bool:
    """Whether `value` is a word of the closed vocabulary `ty`; a type without one has no literal."""
    ty = ty.removesuffix("?")
    if ty == "Bool":
        return isinstance(value, bool)
    vocabulary = {"PhaseId": ["Prepare", "Core", "Cleanup"], "ViewId": ["global", "local"], "JournalRangeRef": ["session"],
                  "LogFormat": ["c600log", "c600", "mpult"]}.get(ty) or words(ty) or []
    return isinstance(value, str) and value in vocabulary


def form(ty: str, value: object) -> bool:
    """Whether an operand's literal has the form of its type (rust/c600-command/src/forms.rs where that file knows it)."""
    limit = {"CapId": 600, "CellId": 600, "OrbitId": 35, "PieceId": 177_120, "PositionId": 177_120}.get(ty)
    if limit or ty in ("Nat", "ExactRotationRef", "PinnedMenuLetter"):
        return type(value) is int and 0 <= value and (not limit or value < limit)
    if ty == "WordRef":
        return isinstance(value, list) and bool(value) and all(type(n) is int and n for n in value)
    if ty == "List<Text>":
        return isinstance(value, list) and all(isinstance(item, str) for item in value)
    if ty == "Map<Text,Text>":
        return isinstance(value, dict) and all(isinstance(item, str) for item in value.values())
    return isinstance(value, str) and bool(value)


def fits(ty: str, given: str) -> bool:
    """Whether a value of type `given` can stand where the table asks for `ty`, which may be a union or optional."""
    parts = [part.strip() for part in ty.removesuffix("?").split("|")]
    return any(given == part or given in ACCEPTS.get(part, ()) for part in parts)


# ---- the tasks ---------------------------------------------------------------------------------------------------------

def solver_view(task: dict) -> dict:
    """All that a solver sees of its task; the prompt, its level's cards and the window are the rest (packet.md)."""
    return {name: task[name] for name in SOLVER_FIELDS if name in task}


def check_tasks(doc: dict) -> list[str]:
    errors = []
    if doc.get("format") != TASKS_FORMAT or type(doc.get("version")) is not int:
        errors.append(f"tasks: the format is {TASKS_FORMAT} with a whole version")
    tasks = doc.get("tasks", [])
    ids = [task.get("id") for task in tasks]
    if ids != doc.get("order") or ids != [f"M{n}" for n in range(1, TASK_COUNT + 1)]:
        errors.append(f"tasks: the order is M1 to M{TASK_COUNT}, each once")
    for task in tasks:
        name = task.get("id")
        if task.get("level") not in LEVELS:
            errors.append(f"{name}: unknown level {task.get('level')!r}")
        limits = task.get("limits", {})
        if list(limits) != ["decisions", "actions", "minutes"] or not all(type(n) is int and n > 0 for n in limits.values()):
            errors.append(f"{name}: limits are decisions, actions and minutes")
        for field in ("brief", "passed", "may_use", "covers"):
            if not task.get(field):
                errors.append(f"{name}: {field} is missing")
    if [row.get("id") for row in doc.get("common", [])] != [f"G{n}" for n in range(1, 9)]:
        errors.append("tasks: the common checks are G1 to G8")
    checks = [row.get("id") for row in doc.get("checks", [])]
    if len(set(checks)) != len(checks):
        errors.append("tasks: a companion check's id is used twice")
    for row in doc.get("checks", []):
        if row.get("on") not in [*ids, "all"] or not row.get("text") or not row.get("row"):
            errors.append(f"{row.get('id')}: a companion check names its task, its row and what it tests")
    return errors


# ---- the scripts -------------------------------------------------------------------------------------------------------

def outcome(step: dict) -> str | None:
    return (step.get("expect") or {}).get("outcome")


class Script:
    """One script's check: its operands, then its steps in order with the results and the histories they leave."""

    def __init__(self, doc: dict, table: Table) -> None:
        self.doc, self.table, self.errors = doc, table, []
        self.operands: dict[str, dict] = doc.get("operands", {})
        self.gives: dict[str, str] = {}
        self.sessions = {
            name: {"state": start["state"], "moves": [(entry, None) for entry in start["moves"]], "moves redo": [],
                   "layout": [(entry, None) for entry in start["layout"]], "layout redo": []}
            for name, start in doc["start"]["sessions"].items()}

    def check(self) -> list[str]:
        name = self.doc.get("id")
        if self.doc.get("format") != SCRIPT_FORMAT:
            self.errors.append(f"{name}: the format is {SCRIPT_FORMAT}")
        for operand, spec in self.operands.items():
            if spec.get("given_by") not in ("brief", "script", "fixture"):
                self.errors.append(f"{name} {operand}: given_by is brief, script or fixture")
            if spec.get("value") is None:
                if spec.get("until") != "P10":
                    self.errors.append(f"{name} {operand}: an open operand says until when")
            elif not form(spec["type"], spec["value"]):
                self.errors.append(f"{name} {operand}: {spec['value']!r} is not a {spec['type']}")
        for field in ("title", "twin", "steps"):
            if not self.doc.get(field):
                self.errors.append(f"{name}: {field} is missing")
        seen: list[str] = []
        for step in self.doc["steps"]:
            at = f"{name} step {step.get('id')}"
            number = re.match(r"\d+", str(step.get("id")))
            if not number or step["id"] in seen or (seen and int(number[0]) < int(re.match(r"\d+", seen[-1])[0])):
                self.errors.append(f"{at}: step ids are the text's numbers, in order, each once")
            seen.append(str(step.get("id")))
            self.errors += [f"{at}: {error}" for error in self.step(step)]
            self.gives |= {f"{step.get('id')}.{result}": ty for result, ty in step.get("gives", {}).items()}
        for row in self.doc.get("must_fail", []):
            if row.get("fails_at") not in seen or not row.get("change"):
                self.errors.append(f"{name} {row.get('id')}: a broken copy names its change and the step where it fails")
        return self.errors

    def step(self, step: dict) -> list[str]:
        errors = [f"unknown field {field!r}" for field in sorted(set(step) - STEP_FIELDS)]
        if sum(kind in step for kind in ("command", "act", "type")) != 1:
            return errors + ["a step is one command, one act or one typed text"]
        mark, needs = step.get("mark"), step.get("needs")
        if mark not in MARKS:
            errors.append(f"unknown mark {mark!r}")
        if needs is not None and needs not in PACKAGES or (needs is None) != (mark == "ok") and mark != "-":
            errors.append("a step that is not ok needs one package, and one that is ok needs none")
        if "type" in step and self.operands.get(step["type"], {}).get("type") != "Text":
            errors.append(f"no text operand is named {step['type']!r}")
        row, arguments = None, {}
        if "command" in step:
            row, arguments, found = self.row(step)
            errors += found
        elif mark in ("S", "R", "D"):
            errors.append(f"an act has no command row, so its mark is not {mark}")
        key = step.get("key")
        if key and "command" in step and (key, step["command"]) not in self.table.keys and not step.get("disagrees"):
            errors.append(f"the frozen key map does not give {key} to {step['command']}")
        if row is not None:
            for name, spec in step.get("arguments", {}).items():
                if name not in arguments:
                    errors.append(f"{step['command']} has no argument {name!r}")
                else:
                    errors += self.argument(step, name, arguments[name], spec)
            errors += self.missing(step, arguments)
        return errors + self.expectation(step, row)

    def row(self, step: dict) -> tuple[dict | None, dict, list[str]]:
        """The step's command row with the argument types the script has to give, and what is wrong with the command."""
        command = step["command"]
        if step.get("mark") == "D":
            if command in self.table.rows:
                return None, {}, [f"{command} is in the command table now: change its mark"]
            if command not in self.table.drafts or command not in DRAFT_ARGUMENTS:
                return None, {}, [f"{command} is no draft row"]
            if step.get("undo") not in UNDO:
                return None, {}, [f"{command} is a draft row without an undo class: the step states one"]
            return {"undo": step["undo"], "kind": "draft", "gates": []}, DRAFT_ARGUMENTS[command], []
        if step.get("mark") == "0":
            return None, {}, ["a command with mark 0 has a row after all: change its mark"]
        if command not in self.table.rows:
            return None, {}, [f"unknown command {command!r}"]
        row = self.table.rows[command]
        errors = []
        if "undo" in step and not step.get("disagrees"):
            errors.append("a step states an undo class for a draft row, or says how it disagrees with the table")
        answered = step.get("answer") in ("confirm", "cancel")
        if outcome(step) != "refused" and answered != ("confirm" in row["gates"]) and not step.get("disagrees"):
            errors.append(f"{command}: the table's confirm gate and the step's answer to it differ")
        return row | {"undo": step.get("undo", row["undo"])}, \
            {name: ty for name, ty in row["arguments"].items() if ty != "UserActionToken"}, errors

    def missing(self, step: dict, arguments: dict) -> list[str]:
        omits = step.get("omits", [])
        absent = [name for name, ty in arguments.items() if not ty.endswith("?") and name not in step.get("arguments", {})]
        if omits and outcome(step) != "refused":
            return ["only a refused step leaves an argument out"]
        return [] if sorted(absent) == sorted(omits) else [f"missing arguments {absent}, of which {omits} are left out on purpose"]

    def argument(self, step: dict, name: str, ty: str, spec: object) -> list[str]:
        kinds = [kind for kind in ("operand", "from", "value", "free", "program") if isinstance(spec, dict) and kind in spec]
        if len(kinds) != 1 or set(spec) - {kinds[0], "pick"} or ("pick" in spec and kinds != ["from"]):
            return [f"{name}: an argument is one operand, from, value, free or program"]
        kind, given = kinds[0], spec[kinds[0]]
        errors, owner = [], None
        if kind == "value":
            if not closed(ty, given):
                errors.append(f"{name}: {given!r} is no word of {ty}; a literal of the solution belongs in the operands")
        elif kind == "free":
            if ty not in FREE:
                errors.append(f"{name}: a {ty} is not left to the player")
        elif kind == "program":
            if ty.removesuffix("?") not in PROGRAM.get(given, ()):
                errors.append(f"{name}: the program supplies no {ty} as {given!r}")
        elif kind == "operand":
            operand = self.operands.get(given)
            if operand is None:
                return [f"{name}: no operand is named {given!r}"]
            owner = operand["given_by"]
            if not fits(ty, operand["type"]):
                errors.append(f"{name}: {given} is a {operand['type']}, not a {ty}")
        else:
            result = self.gives.get(given)
            if result is None:
                return [f"{name}: no earlier step gives {given!r}"]
            if "pick" in spec:
                rows = re.fullmatch(r"List<(\w+)>", result)
                result = rows[1] if rows else f"{result}, which is no list"
                if spec["pick"] != "last" and self.operands.get(spec["pick"], {}).get("given_by") != "script":
                    errors.append(f"{name}: a row is picked by the script, not {spec['pick']!r}")
            if not fits(ty, result):
                errors.append(f"{name}: {given} is a {result}, not a {ty}")
        parts = ty.removesuffix("?").split("|")
        target = any(part in TARGETS for part in parts) or (step["command"], name) in TARGET_ARGUMENTS
        if target and owner != "brief":
            errors.append(f"{name}: a target that the solver did not choose; the task has to name it")
        elif any(part in CHOICES for part in parts) and (kind == "program" or owner == "fixture"):
            errors.append(f"{name}: a choice that the solver did not make")
        return errors

    def expectation(self, step: dict, row: dict | None) -> list[str]:
        expect = step.get("expect") or {}
        lost = [field for field in ("outcome", "state", "moves", "layout", "check") if not expect.get(field)]
        if lost or expect["outcome"] not in OUTCOMES or not all(isinstance(text, str) and text for text in expect["check"]):
            return [f"missing expectation: {', '.join(lost) or 'an outcome or a check'}"]
        session = self.sessions.get(step.get("in") or next(iter(self.sessions)))
        if session is None:
            return [f"unknown session {step['in']!r}"]
        errors = self.play(session, step.get("command"), row, expect) if row and expect["outcome"] == "done" else []
        after = {"state": session["state"]} | {
            name: [session[name][-1][0] if session[name] else None, session[f"{name} redo"][-1][0] if session[f"{name} redo"] else None]
            for name in ("moves", "layout")}
        return errors + [f"expects {name} {expect[name]}, but the steps so far leave {now}" for name, now in after.items()
                         if expect[name] != now]

    @staticmethod
    def play(session: dict, command: str, row: dict, expect: dict) -> list[str]:
        """Plays a completed command on its session. An entry is (name, (state before, state after)); an entry of the start
        state has no states, because taking it back would undo a prepared action (G3)."""
        history = "layout" if row["undo"] == "layout" else "moves"
        done, redo = session[history], session[f"{history} redo"]
        if command in ("session.undo", "layout.undo", "session.redo", "layout.redo"):
            source, target, side = (done, redo, 0) if command.endswith("undo") else (redo, done, 1)
            if not source:
                return ["there is nothing to undo or redo"]
            if source[-1][1] is None:
                return ["it takes back a prepared action (G3)"]
            entry = source.pop()
            target.append(entry)
            if history == "moves":
                session["state"] = entry[1][side]
            return []
        if row["undo"] == "none":
            return []
        name = expect[history][0]
        if name is None or name in [entry[0] for entry in done]:
            return [f"the command writes one entry of the {history} history, and the step names none"]
        before = session["state"]
        if row["kind"] == "commit":
            session["state"] = expect["state"]
        done.append((name, (before, session["state"])))
        redo.clear()
        return []


def waiting(script: dict) -> dict[str, list[str]]:
    """The packages the script still waits for, each with its steps."""
    found: dict[str, list[str]] = {}
    for step in script["steps"]:
        if step.get("needs"):
            found.setdefault(step["needs"], []).append(step["id"])
    return {package: found[package] for package in PACKAGES if package in found}


# ---- what may not leak -------------------------------------------------------------------------------------------------

def patterns(name: str, value: object) -> list[str]:
    """The ways a text can hold an operand: a number only beside its name (`cap 0`, `"cap": 0`), a word as a list, a text
    whole, and each line of a longer text."""
    field = re.escape(name.rsplit(".", 1)[-1])
    if isinstance(value, int):
        return [rf"(?i)\b{field}\b[\"'\s:=]*{value}\b"]
    if isinstance(value, list) and all(isinstance(item, int) for item in value):
        return [r"\[\s*" + r"\s*,\s*".join(str(item) for item in value) + r"\s*\]"]
    if isinstance(value, (list, dict)):
        return [found for item in (value.values() if isinstance(value, dict) else value) for found in patterns(name, item)]
    lines = [line.strip() for line in str(value).splitlines()]
    return [rf"(?<!\w){re.escape(line)}(?!\w)" for line in lines if len(line) >= 12 or len(lines) == 1]


def solution(script: dict) -> dict[str, list[str]]:
    """The operands that the reference chose in the solver's place, with the forms in which a text would give them away."""
    found = {name: patterns(name, spec["value"]) for name, spec in script["operands"].items()
             if spec["given_by"] == "script" and spec["value"] is not None}
    if any(spec.get("pick") == "last" for step in script["steps"] for spec in step.get("arguments", {}).values()):
        found["pick"] = [r"(?i)\blast row\b"]
    return found


def leaks(script: dict, text: str, public: frozenset[str] = frozenset()) -> list[str]:
    """The solution operands of `script` that `text` holds; `public` are forms that a brief of the benchmark gives itself."""
    return [f"{script['id']} {name}" for name, forms in solution(script).items()
            if any(form not in public and re.search(form, text) for form in forms)]


def public_forms(scripts: list[dict]) -> frozenset[str]:
    return frozenset(form for script in scripts for name, spec in script["operands"].items()
                     if spec["given_by"] == "brief" and spec["value"] is not None for form in patterns(name, spec["value"]))


def check_leaks(tasks: dict, scripts: list[dict], folder: Path = HERE) -> list[str]:
    """No solution stands in a file that leaves this folder's private side, and none at all in what its own solver sees."""
    errors, public = [], public_forms(scripts)
    prompt = (folder / "solver_prompt.md").read_text(encoding="utf-8")
    for name in ("tasks.json", "packet.md", "solver_prompt.md"):
        text = (folder / name).read_text(encoding="utf-8")
        errors += [f"{name} gives away {found}" for script in scripts for found in leaks(script, text, public)]
    by_id = {task["id"]: task for task in tasks["tasks"]}
    for script in scripts:
        if script["task"] in by_id:
            seen = json.dumps(solver_view(by_id[script["task"]]), ensure_ascii=False) + prompt
            errors += [f"the solver of {script['task']} sees {found}" for found in leaks(script, seen)]
    return errors


def load_all(folder: Path = HERE) -> tuple[dict, list[dict]]:
    paths = sorted((folder / "scripts").glob("*.json"), key=lambda path: (len(path.stem), path.stem))
    return load(folder / "tasks.json"), [load(path) for path in paths]


def check_all(tasks: dict, scripts: list[dict], table: Table) -> list[str]:
    errors = check_tasks(tasks)
    if sorted(script.get("task") for script in scripts) != sorted(tasks["order"]):
        errors.append("every task has exactly one script")
    for script in scripts:
        errors += Script(script, table).check()
        planned = [row["id"] for row in tasks["checks"] if row["on"] == script["task"]]
        if [row["id"] for row in script.get("companions", [])] != planned:
            errors.append(f"{script['id']}: its companion checks are {planned}")
    return errors


def main() -> int:
    tasks, scripts = load_all()
    errors = check_all(tasks, scripts, Table()) + check_leaks(tasks, scripts)
    steps = sum(len(script["steps"]) for script in scripts)
    print(f"{len(tasks['tasks'])} tasks, {len(scripts)} scripts, {steps} steps, {len(tasks['checks'])} companion checks, "
          f"{len(errors)} errors")
    for error in errors:
        print(f"error: {error}")
    print("\nWaiting, by script (package: steps)")
    packages: dict[str, list[str]] = {}
    for script in scripts:
        lists = waiting(script)
        print(f"  {script['id']:<4}" + "; ".join(f"{package}: {', '.join(ids)}" for package, ids in lists.items()))
        for package in lists:
            packages.setdefault(package, []).append(script["id"])
    print("\nWaiting, by package (scripts)")
    for package in PACKAGES:
        if package in packages:
            print(f"  {package:<4}{', '.join(packages[package])}")
    print("\nOperands that the generator writes when P10 is done")
    for script in scripts:
        names = [name for name, spec in script["operands"].items() if spec["value"] is None]
        if names:
            print(f"  {script['id']:<4}{', '.join(names)}")
    print("\nWhere the text and the source disagree (the text is kept)")
    for script in scripts:
        for step in script["steps"]:
            if step.get("disagrees"):
                print(f"  {script['id']} step {step['id']}: {step['disagrees']}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
