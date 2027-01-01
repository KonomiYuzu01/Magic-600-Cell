"""K2's solver-agent benchmark: checks the tasks and their reference scripts, and says what each script waits for.

tasks.json holds the tasks M1 to M11. scripts/ holds one reference script for each, B1 to B11: they are the solutions, so
no solver agent may ever read them. `solver_view` is all that a solver sees of its task.

A script is a list of steps. A step is one of three things: a `command` of the command table with its `arguments` by
name, an `act` that no command row names, or a `type` of an operand's text. An argument is one of:

- {"operand": NAME}: an operand of the script. `given_by` says whose it is: `brief` when the task names it to the
  solver, and then it is one of the task's `named` objects or the brief says its value; `script` when the reference chose it
  in the solver's place (a solution); `fixture` when the start state holds it.
- {"from": "STEP.RESULT"}: a result that an earlier completed step `gives`, of the type that its command returns; with
  "pick", one row of a list: `last`, or an operand of the row's type. What a command returns comes in no other way, but for
  PROVIDED. Previews, lists and predicates end (LIVES), and then no completed step takes them.
- {"value": V}: a word of a closed vocabulary. Any other literal belongs in the operands, where the leak test reads it.
- {"free": TEXT}: a display value that the player binds at sealing.
- {"program": WHAT}: a value that the program supplies beside the solver's act, never a target or a choice.

A UserActionToken is never written: the solver's act makes it (as the layer's own check of names leaves it out).
`expect` holds the outcome, the state after the step, and for each history its undo and its redo target after the step.
The checker plays the histories by the command's undo class and compares; a rollback names its entry with `to`. The start's
`moves` name every entry that is prepared. A session with `opened_by` is a practice copy that begins at that step, and its
`moves` are what it holds right after it; until the way back the solve is suspended. `orbit_not` is an orbit that must not be
the working one at the start; the player checks it before the first command. `answer` is the solver's to a confirmation.
`mark` is the benchmark text's: ok, S (engine code without its route), R (a table row without code), D (a draft row), 0 (no
row), - (the text gives none); `needs` is the package that brings what is missing, and `awaits` says that a result is one
that P4 has yet to bring. `disagrees` says by field where the text and the source differ; the text is kept, and only that
field's check is left out.

    python -B renderer/shell/k2_reference/check.py

prints each script's waiting list and exits with 1 when anything is wrong. What a solver sees is pinned: a changed brief,
prompt or message fails until somebody has read it for a hint and renewed its digest in SEEN. No search of the wording can
do that. It calls no model and opens no window.
Standard library only.
"""
from __future__ import annotations

import hashlib
import json
import math
import re
import sys
from functools import cache
from itertools import combinations
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
TABLE = ROOT / "docs" / "progress" / "1.0" / "command-table.json"
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"
DRAFTS = (DESIGN / "command-rows-d02.json", DESIGN / "command-rows-d03.json")
KEYMAP = DESIGN / "keymap.json"
MENU = ROOT / "research" / "jumbling" / "fixtures" / "wj-I_a.json"
ATLAS = ROOT / "assets" / "seed_atlas.json"

TASKS_FORMAT = "m600-k2-tasks/1"
LONG_FORMAT = "m600-k2-long-units/1"
LONG_IDS = ("ES", "EJ")
LONG_RUNS = ("run1", "run2")
GLOSSARY = ROOT / "docs" / "progress" / "1.0" / "glossary" / "terms.json"
EJ_WORDS = HERE / "ej_words.json"
START_RS = ROOT / "renderer" / "bridge" / "host" / "src" / "bin" / "c600-k2-fixtures" / "start.rs"
SCRIPT_FORMAT = "m600-k2-script/1"
TASK_COUNT = 11
LEVELS = ("newcomer", "practitioner", "solver", "expert", "researcher")
# All that a solver sees of its task (benchmark, C.3). `named` holds the names that the generator gives beside the brief.
SOLVER_FIELDS = ("level", "brief", "named", "limits")
PACKAGES = tuple([f"P{n}" for n in range(11)] + [f"C{n}" for n in range(1, 6)])
MESSAGES = ("prompt", "formal", "reminder", "continued", "entry", "greeting", "moment", "whole", "questions", "report", "again")  # of solver_prompt.md
MARKS = ("ok", "S", "R", "D", "0", "-")
OUTCOMES = ("done", "refused", "cancelled")
UNDO = ("journal", "workspace", "layout", "none")

# The arguments of the draft rows: their notes give them in words only.
DRAFT_ARGUMENTS = {
    "jumble.cap.name": {"cap": "CapId"},
    "jumble.repair.focus": {"row": "RepairRow", "step": "RepairStep"}, "jumble.repair.stage": {"row": "RepairRow"},
    "view.committed": {"view": "ViewId"},
}
# What a completed command returns to later steps. The table's rows name no results; their notes and the engine's code do.
RETURNS = {
    "twist.apply": {"entry": "JournalEntry"}, "operation.phase.append_twist": {"draft": "ResolvedDraftRef"},
    "operation.preview": {"preview": "PreviewId"}, "view.open": {"view": "ViewId"},
    "setup.search": {"rows": "List<SetupRow>"}, "setup.row.use": {"draft": "ResolvedDraftRef"},
    "recording.start": {"recording": "RecordingRef"}, "recording.convert": {"draft": "ResolvedDraftRef", "word": "WordRef"},
    "macro.save": {"macro": "MacroRevisionRef"}, "macro.add": {"draft": "ResolvedDraftRef"},
    "structure.layer": {"filter": "FilterRef"}, "filter.preview": {"preview": "FilterPreviewRef"},
    "filter.save": {"filter": "SavedFilterRef"}, "filter.load": {"filter": "FilterRef"},
    "file.document.new": {"document": "DocumentRef"}, "file.document.open": {"document": "DocumentRef"},
    "file.log.check": {"checked": "CheckedFileRef"}, "jumble.repair.list": {"rows": "List<RepairRow>"},
    "jumble.repair.stage": {"draft": "ResolvedDraftRef", "letters": "List<(CapId,PinnedMenuLetter)>"},
    "research.check.run": {"run": "ResearchRun"},
}
# What a preview with Jumble on has to return, once P4 brings one: today's engine refuses operation.preview there
# (retained_mode in rust/c600-command/src/layer.rs), and its preview with Jumble off returns no poses.
AWAITED = {"post": "Digest<poses>", "orbits": "OrbitIds"}
# The table says Text for a run; it is the one that research.check.run returned.
NARROWER = {("research.check.report", "run"): "ResearchRun", ("research.run.reproduce", "run"): "ResearchRun"}
# A value of a type that a command returns, or that is a row of its list, comes only from a step. The start states hold two:
PROVIDED = {
    ("B3", "MacroRevisionRef"): "the library has three macros before the first step",
    ("B11", "JournalEntry"): "the history has three entries before the first step",
}
MADE = {ty for results in (*RETURNS.values(), AWAITED) for ty in results.values()}
MADE |= {ty[5:-1] for ty in MADE if ty.startswith("List<")}
PREVIEWS = ("operation.preview", "filter.preview")
# The commands whose results end, each with the later ones that end them: a newer result, or a change of what it was made
# from. A restart ends them all and a commit all but a predicate, which is a workspace record: only a new write of it, an
# undo's included, ends it with its previews (rust/c600-command/src/filter.rs).
PREDICATES = ("structure.layer", "filter.load")
REWRITES = (*PREDICATES, "session.undo", "session.redo", "session.rollback")
LIVES = {
    "operation.preview": ("operation.preview",), "filter.preview": REWRITES, "structure.layer": REWRITES,
    "filter.load": REWRITES, "jumble.repair.list": ("jumble.repair.list", "jumble.cap.name"),
    "setup.search": ("setup.search", "orbit.switch", "buffer.assign", "target.current.set"),
}
# A refused use ends a preview, but for this code: a press before the preview has been seen long enough
# (rust/c600-command/tests/settle.rs).
SPARED = ("KN5:busy.preview_settling",)
# The steps whose confirmation the benchmark is about: each script has them, with these commands.
CONFIRMED = (("B3", "2a", "orbit.switch"), ("B3", "2b", "orbit.switch"), ("B6", "1", "session.practice"),
             ("B6", "6", "session.practice"))
# The commands that set a role of the working orbit. No script takes a role back by an undo, so none is followed there.
ROLES = ("target.current.set", "buffer.assign")
RAIL = "the orbit rail"
DISAGREEING = ("answer", "key", "undo")
# The layout history's own two rows are commits that change no state; exploration does not pause them.
LAYOUT_ROWS = ("layout.undo", "layout.redo")
# What the program may supply beside the solver's act, with its type.
PROGRAM = {
    "hint": ("ActionHint",), "revision": ("RevisionRef",), "snapshot": ("StateRef",),
    "chunk": ("PositiveNat", "PositiveNat<letters>"), "fields": ("Set<PrefixField>",), "session": ("SessionRef",),
    "present state": ("FixtureRef",), "practice session": ("PracticeSessionRef",), "focus": ("TermOrCommandId",),
    "practice fixture": ("FixtureRef",), "suspended solve": ("PracticeSessionRef",),
    "new view": ("ViewId",),
}
FREE = ("DisplayRotation", "DisplayScale", "DensityPresetId")
# Types that take another type's value: a canonical object is a piece, a place or a cell; a check reads the file that a
# FileRef names; the editor runs an exported command and its proposal is the draft; a History entry is a view's source.
ACCEPTS = {"CanonicalObjectRef": ("PieceId", "PositionId", "CellId"), "FileDigestRef": ("FileRef",),
           "ResolvedDraftRef": ("ExportedCommand",), "ViewSourceRef": ("JournalEntry",), "ActionNumber": ("JournalEntry",)}
# A target is a thing the task names; a choice is a thing the solver picks. The program supplies neither (G6).
TARGETS = ("PieceId", "PositionId", "OrbitId", "CellId", "CanonicalObjectRef")
FROM_C1 = ("CapId", "CellId")  # the window names number 0 of these C1, and a brief says it as the window does
TARGET_ARGUMENTS = (("jumble.cap.name", "cap"), ("jumble.repair.list", "cap"), ("structure.layer", "layer"))
CHOICES = ("CapId", "ExactRotationRef", "PinnedMenuLetter", "MacroRevisionRef", "WordRef", "ResolvedDraftRef", "SetupRow",
           "RepairRow", "List<(CapId,PinnedMenuLetter)>")
STEP_FIELDS = {"id", "in", "command", "act", "type", "key", "on", "mark", "needs", "awaits", "arguments", "omits", "answer",
               "undo", "gives", "to", "expect", "note", "disagrees"}
ORDINALS = ("", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth")
BUFFERS = "these two buffer places"
M10_LOG_NAMES = frozenset({"files/log-1.c600log", "files/log-2.c600log"})
# The digest of each text that a solver sees (`digests`). Renew one only after you have read the new text for a hint.
SEEN = {
    "M1": "1809dfe7ddcc09c1395742d579f1411c348129e9a3fa9ad1fdc8658dadc3a670",
    "M2": "c56eb8001dea5668f745225d5251cdcb2deebe92e766db395d55dd5df3cc5837",
    "M3": "a2f7a11f362a66c7609ee9ff8ba73af5c8df95b6ab7b0f5232a27b1a970d97b8",
    "M4": "39f6a5321dfb4e6e84ff812b25e811daa2503c26d5acd8c7d16e8a5c93f6cdb0",
    "M5": "496834d1159708e0bd97e7cf7c5dd1eb2a72c58c577bab2eab317fd8b78f504d",
    "M6": "7eeb75f01c422973d18cd423529b21c6db6beb93e85dbc0eb32551fb44cd8804",
    "M7": "ea8971b00b1ffc84f24a652308376c228f81e295e4812e827679413e09641b5d",
    "M8": "47334f8d37355812e8becfb876eae38c5e7dcae4b530c8c0e418edf838fccb6e",
    "M9": "48cd970629f6de9c46e10ec0be3bea14b6221487cfb1baf767e64a614049a2f1",
    "M10": "5e50bea7fd8b766744b964b22057438f04a241ca5d62da9df98b99be7f621b62",
    "M11": "b5cc9679741785140d5db2f91df96d8e02ca3e8fef2d10f5844e81d262ba2045",
    "ES": "fc46aff4153d490f342bfd699b1a22011043eedc05259aba9b795a1f3ba0d535",
    "EJ": "e8948ddac57bd1f9fa168b06c347e8eecdba5c518e8c8a254df8abdf8805e69d",
    "M1 run2": "3ea4c2cf0f89f553998c941d7345db1f63f0078182f0f2bc8156a7f6bd15061e",
    "M2 run2": "c218152839f277e02ad66bd075619a08c6a1889e0edb06895abfc0c57cbbe4b4",
    "M3 run2": "13767a6eb3eb2bf1eaba318ba362eeb344d5854e79a7cec910b5ba9154dbf226",
    "M4 run2": "8a5ccb15aab8e6ed5016c378c541a48f92795e21d18ba3596e025209ad6b40c8",
    "M5 run2": "d6d3242274f6547775ea1e87f5a567962997f6140891f32501cac8b7726e6d1c",
    "M6 run2": "963e1fbd35c2d30e2c6beda2df05ab65ee0843f3e6f97fb18b1b412fdb307bf4",
    "M7 run2": "c306ebfea5046eeea4d34f51694e854e7f3405eeeb4c93c18a7eee9a4147ffff",
    "M8 run2": "b2012cb1ebd66d6da6f70939bc6f9a2c47c480301c2a4205e5cc3c0de7aa5635",
    "M9 run2": "69ded4474d33b98516f55379bb4c4614f7fcc4b49ab9966699cef6d011298c44",
    "M10 run2": "3171337c41786eac90bd007144eeb8bf8ff29c9ade9f3313273978a1b4396c20",
    "M11 run2": "5ca2f3f7aeca3a96d0b117a614d590e80c303d2e1c8a4b480177e106ecf245f3",
    "ES run2": "7ae668b346594361da8d55070bbfbe53eea1766f0efe91f9ed311660f1ec3f70",
    "EJ run2": "8038611b53754e49f5f39d40827c17aa645f7c16ed31a471c178cab72f6b1c9a",
    "handover ES": "ea3f916a23ab2ad42133dc396db07a8009a560a09468ee0653d650779e75f8c7",
    "handover EJ": "d2fb4e3e6d7458e29d41f6f600e5bbccd4323d11eb65b31a0cf9cfb098de9b37",
    "prompt": "a33511e763dba0e57c1be3be0202de9761aefdb5028c8f035e78e61407233034",
    "formal": "f997875d5608c9f27e99bddf2d504c6878b12a3e9174919876de8a676dd444e0",
    "reminder": "73212f6d9dba90f04d2459447bb83586225a43d74e9dd1c8bb94a373a8f4c762",
    "continued": "6e45fc0b65e9be00b9dd9c91a10910c8aad62b2873f7205d5ae4ccf493affae0",
    "entry": "ccc276f42523521a15ee1d830833c2448af228167a238c3ee3689c0da09d2a1c",
    "greeting": "fc61460ea9e6735c2d291684953670ed29b5eebb358d617f744817dc76f15ace",
    "moment": "b7d06498b9972f63d6c70717977967af51fe3fc9d11833ceccf0be22c0b7a766",
    "whole": "ed98655a8488a02145dad755e86be95d814f82e363e7cd93d9dd386a0b17ff06",
    "questions": "657c6e19b480a5fbe4d22e87d5b098451a8858ea9ea89f595edc7046eb347d78",
    "report": "6cdd216a7de9d9e88f9df82312a04f5a1824dc16eaaf1876ceb47c03d2a2b704",
    "again": "4ddd1eefe26205c68d925b8cc005be4aae32dfd3791e87bd78c9d0a7c1cc08af",
    "tools": "2c51240c24d35fd76f53fb1d70485aaf801cc9ad36ee367200d6e7bddde709c7",
}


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


def vocabulary(ty: str) -> list | None:
    """The values of a closed vocabulary, and None for a type that has none. A repair has two or three twists, so its row
    has at most three steps to look at."""
    ty = ty.removesuffix("?")
    return {"Bool": [False, True], "PhaseId": ["Prepare", "Core", "Cleanup"], "ViewId": ["global", "local"],
            "JournalRangeRef": ["session"], "LogFormat": ["c600log", "c600", "mpult"], "RepairStep": [1, 2, 3]}.get(ty) or words(ty)


def closed(ty: str, value: object) -> bool:
    """Whether `value` is a word of the closed vocabulary `ty`; a type without one has no literal."""
    return any(type(value) is type(word) and value == word for word in vocabulary(ty) or [])


def form(ty: str, value: object) -> bool:
    """Whether an operand's literal has the form of its type (rust/c600-command/src/forms.rs where that file knows it)."""
    if vocabulary(ty) is not None:
        return closed(ty, value)
    if ty in ("ExactRotationRef", "PinnedMenuLetter"):  # item 0 of the pinned menu is the identity, which is no turn
        return type(value) is int and 0 < value < len(angles())
    limit = {"CapId": 600, "CellId": 600, "OrbitId": 35, "PieceId": 177_120, "PositionId": 177_120}.get(ty)
    if limit or ty == "Nat":
        return type(value) is int and 0 <= value and (not limit or value < limit)
    if ty == "JournalEntry":  # rust/c600-command/src/journal.rs, event_order
        order = re.fullmatch(r"e(0|[1-9][0-9]{0,19})", value) if isinstance(value, str) else None
        return order is not None and int(order[1]) < 2**64
    if ty == "SetupRow":
        return setup_row(value) is not None
    if ty == "WordRef":
        return isinstance(value, list) and bool(value) and all(type(n) is int and n for n in value)
    if ty == "List<Text>":
        return isinstance(value, list) and all(isinstance(item, str) for item in value)
    if ty == "Map<Text,Text>":
        return isinstance(value, dict) and all(isinstance(item, str) for item in value.values())
    return isinstance(value, str) and bool(value)


def canonical(value: object) -> str:
    return json.dumps(value, separators=(",", ":"), sort_keys=True)


@cache
def trees() -> dict[int, tuple[int, int]]:
    """For each orbit the number of nodes of its execution tree, and the length of the longest setup in it."""
    return {row["orbit"]: (row["oriented_states"], row["setup_depth_max"]) for row in load(ATLAS)}


def setup_row(value: object) -> dict | None:
    """The setup row that a canonical JSON text holds: exactly the orbit, the node of its execution tree, and the setup, which
    is the path of letters from the tree's root to that node. None for anything else."""
    try:
        row = json.loads(value) if isinstance(value, str) else None
    except ValueError:
        return None
    if not isinstance(row, dict) or set(row) != {"node", "orbit", "setup"} or canonical(row) != value:
        return None
    node, setup = row["node"], row["setup"]
    if not form("OrbitId", row["orbit"]) or type(node) is not int or not isinstance(setup, list):
        return None
    nodes, longest = trees()[row["orbit"]]
    letters = all(type(letter) is int and 0 < abs(letter) <= 1200 for letter in setup)
    return row if 0 <= node < nodes and len(setup) <= longest and letters else None


def live_row(wanted: str, rows: list) -> dict:
    """The one row of a live setup list with the node, the orbit and the setup of the operand `wanted`. Whoever plays or checks
    the step that uses a row takes it from the list of the step before, never from the operand."""
    if setup_row(wanted) is None:
        raise ValueError(f"{wanted!r} is no setup row")
    found = [row for row in rows if canonical(row) == wanted]
    if len(found) != 1:
        raise ValueError(f"{len(found)} rows of the live list are {wanted}")
    return found[0]


def fits(ty: str, given: str) -> bool:
    """Whether a value of type `given` can stand where the table asks for `ty`, which may be a union or optional. A
    vocabulary is one type, and its words are none."""
    if words(ty):
        return words(ty) == words(given)
    parts = [part.strip() for part in ty.removesuffix("?").split("|")]
    return any(given == part or given in ACCEPTS.get(part, ()) for part in parts)


@cache
def angles() -> list[int]:
    """The angle of each item of the pinned menu in whole degrees, from the trace of its matrix. An entry (a, b, c) of the
    matrix is (a + b * sqrt 5) / c."""
    traces = [sum((row[n][0] + row[n][1] * math.sqrt(5)) / row[n][2] for n, row in enumerate(item["matrix"]))
              for item in load(MENU)["menu"]["base"]]
    return [round(math.degrees(math.acos(max(-1.0, min(1.0, trace / 2 - 1))))) for trace in traces]


# ---- what a brief gives ------------------------------------------------------------------------------------------------

def told(name: str, spec: dict) -> str:
    """The words with which a brief gives an operand of this name, type and value."""
    ty, value = spec["type"], spec.get("value")
    if ty == "PieceId":
        return f"piece {name}"
    if ty == "PositionId":
        return BUFFERS if name in ("A", "B") else f"bring {name.removesuffix('.home')} home"
    if ty == "Nat":
        return f"{ORDINALS[value] if type(value) is int and 0 < value < len(ORDINALS) else value} layer"
    if ty == "Text":
        record = re.search(r"\bR\d+\b", str(value))
        return f"claim {record[0] if record else value}"
    if ty == "TermOrCommandId":
        return f"this {name}"
    if ty in FROM_C1 and isinstance(value, int):
        return f"cap C{value + 1}" if ty == "CapId" else f"cell {value + 1}"
    return f"{ty.removesuffix('Id').lower()} {value}"


def told_there(command: str, argument: str, name: str, spec: dict) -> str:
    """The words with which a brief gives an operand its place in a command: a piece that it names is not yet the target."""
    return {("target.current.set", "piece"): f"bring {name} home",
            ("target.current.set", "destination"): f"bring {name.removesuffix('.home')} home",
            ("buffer.assign", "position"): BUFFERS}.get((command, argument)) or told(name, spec)


def called(name: str, spec: dict) -> str | None:
    """The key of the task's `named` under which the generator gives this operand; None when the brief says its value."""
    if spec.get("given_by") == "fixture":
        if spec["type"] == "FileRef":
            return "the two logs"
        return {"manifest": "the archive manifest", "members": "the claim files"}.get(name)
    place = "the two buffer places" if name in ("A", "B") else name.removesuffix(".home")
    return {"PieceId": name, "PositionId": place, "TermOrCommandId": f"this {name}"}.get(spec["type"])


def says(task: dict, phrase: str) -> bool:
    return re.search(rf"(?i)(?<!\w){re.escape(phrase)}(?!\w)", task.get("brief", "")) is not None


# ---- the tasks ---------------------------------------------------------------------------------------------------------

def solver_view(task: dict) -> dict:
    """All that a solver sees of its task; the prompt, its level's cards and the window are the rest (packet.md)."""
    return {name: task[name] for name in SOLVER_FIELDS if name in task}


def marked(text: str, name: str) -> str:
    """The part of solver_prompt.md that is sent."""
    return re.search(rf"<!-- {name}:start -->\n(.+?)\n<!-- {name}:end -->", text, re.S)[1]


def of_run(doc: dict, run: str) -> dict:
    """tasks.json or long_units.json as one formal run plays it. The files hold run 1's words and limits as they were, and those are version 1, whatever
    version a file has by now. For run 2 a short task gets `run2_limits` times as much of each limit, rounded up, and what its `run2` says in place of the same
    fields. A long unit gets what its `run2` says: its limits, the words `plays` in place of the sentence that names run 1's orbits, and its `demands` behind
    the brief."""
    if run != "run2":
        return doc | {"version": 1, "tasks": [{name: value for name, value in task.items() if name != "run2"} for task in doc["tasks"]]}
    if "run2_limits" in doc:
        up, down = doc["run2_limits"]
        return doc | {"tasks": [{name: value for name, value in (task | task.get("run2", {})).items() if name != "run2"} | {
            "limits": {name: -(-most * up // down) for name, most in task["limits"].items()}} for task in doc["tasks"]]}
    tasks = []
    for task in doc["tasks"]:
        task = dict(task)
        own, brief = task.pop("run2"), task["brief"]
        if task.get("orbits"):
            brief, task["orbits"] = brief.replace(orbits_line(task["orbits"]), own["plays"]), None
        tasks.append(task | {"brief": " ".join([brief, *own["demands"]]), "limits": own["limits"]})
    return doc | {"run": run, "tasks": tasks}


def load_long(folder: Path = HERE, run: str = "run1") -> dict:
    return of_run(load(folder / "long_units.json"), run)


def handover(name: str, folder: Path = HERE) -> tuple[str, str]:
    """What the solver of a long unit knows besides its level's cards: the way of its work, and what its own scripts can do."""
    text = (folder / "handover.md").read_text(encoding="utf-8")
    return marked(text, name), marked(text, "scripts")


@cache
def es_seed() -> int:
    match = re.search(r"const ES_SEED:\s*i64\s*=\s*([0-9_]+)\s*;", START_RS.read_text(encoding="utf-8"))
    if match is None:
        raise ValueError("ES_SEED is missing from start.rs")
    return int(match[1].replace("_", ""))


@cache
def hidden_glossary() -> tuple[str, ...]:
    return tuple(word for term in load(GLOSSARY)["terms"] if term.get("learner_facing") is False
                 for word in (term["term"], *term.get("aliases", ())))


def digests(tasks: dict, prompt: str, long_units: dict | None = None) -> dict[str, str]:
    """The digest of each text that a solver sees: its task's part in each run, the prompt, the driver's other messages and the tools."""
    both = tasks, long_units or load(HERE / "long_units.json")
    texts = {task["id"] + more: json.dumps(solver_view(task), sort_keys=True)
             for run, more in (("run1", ""), ("run2", " run2")) for doc in both for task in of_run(doc, run)["tasks"]}
    texts |= {name: marked(prompt, name) for name in MESSAGES}
    texts |= {f"handover {name}": "\n".join(handover(name)) for name in LONG_IDS}
    texts["tools"] = json.dumps(load(HERE / "tools.json"), sort_keys=True)
    return {name: hashlib.sha256(text.encode()).hexdigest() for name, text in texts.items()}


def orbits_line(orbits: list[int]) -> str:
    """The one sentence of ES's brief that says which orbits a run has, written as the window writes them. It says nothing else."""
    return f"This time I restore three orbits only, in this order: {', '.join(f'O{orbit:02d}' for orbit in orbits)}."


def check_long(doc: dict, table: Table | None = None) -> list[str]:
    errors = []
    if doc.get("format") != LONG_FORMAT or type(doc.get("version")) is not int:
        errors.append(f"long_units: the format is {LONG_FORMAT} with a whole version")
    if doc.get("run") not in LONG_RUNS:
        errors.append(f"long_units: run says whose limits these are, {' or '.join(LONG_RUNS)}")
    tasks = doc.get("tasks", [])
    ids = [task.get("id") for task in tasks]
    if ids != doc.get("order") or ids != list(LONG_IDS):
        errors.append("long_units: the order is ES and EJ, each once")
    rows = table or Table()
    ej = load(EJ_WORDS)["states"]
    ej_hidden = [row["name"] for row in ej if row["hidden"]]
    ej_seeds = [str(row["how"]["seed"]) for row in ej]
    seed_text = str(es_seed())
    for task in tasks:
        name, brief = task.get("id"), task.get("brief", "")
        if task.get("level") not in LEVELS:
            errors.append(f"{name}: unknown level {task.get('level')!r}")
        limits = task.get("limits", {})
        if list(limits) != ["decisions", "actions", "minutes"] or not all(
                v is None or (type(v) is int and v > 0) for v in limits.values()):
            errors.append(f"{name}: limits are decisions, actions and minutes (positive int or null)")
        for field in ("name", "brief", "start"):
            if not isinstance(task.get(field), str) or not task[field]:
                errors.append(f"{name}: {field} is missing")
        for field in ("may_use", "passed"):
            if not isinstance(task.get(field), list) or not task[field] or not all(isinstance(x, str) and x for x in task[field]):
                errors.append(f"{name}: {field} is missing")
        if name == "ES":
            if "orbits" not in task or (task["orbits"] is not None and (
                    not isinstance(task["orbits"], list) or len(task["orbits"]) != 3
                    or len(set(task["orbits"])) != 3 or not all(form("OrbitId", o) for o in task["orbits"]))):
                errors.append("ES: orbits is null or three distinct OrbitIds")
            elif task["orbits"] is not None:
                if doc.get("run") != "run1":
                    errors.append("ES: only run 1 names orbits; run 2 has all of them")
                line = orbits_line(task["orbits"])
                if brief.count(line) != 1:
                    errors.append(f"ES: the brief has to say once: {line}")
                brief = brief.replace(line, "", 1)  # what is left of it is held to the rules below: no orbit's number in it
            if task.get("start") != "ES":
                errors.append("ES: start must be 'ES'")
        elif name == "EJ" and (task.get("start") != "EJ4" or "-h" in str(task.get("start"))):
            errors.append("EJ: start must be 'EJ4'")
        for word in hidden_glossary():
            if re.search(rf"(?i)(?<!\w){re.escape(word)}(?!\w)", brief):
                errors.append(f"{name}: brief uses non-learner glossary term {word!r}")
        for cmd in (*rows.rows, *rows.drafts):
            if cmd in brief:
                errors.append(f"{name}: brief names command {cmd!r}")
        if re.search(r"(?i)\.(?:py|rs|json|md|cs|6cs|jsonl|c600log)\b|\bc600[-_]\w+|\bk2_reference\b|\b(?:recipes|protection|setups|session|jumble)\.\w+", brief):
            errors.append(f"{name}: brief names a file or program part")
        if re.search(r"(?i)\borbit\s*O?\d+\b|\bO\d+\b|\bword\[|\[\s*-?\d+\s*,", brief):
            errors.append(f"{name}: brief gives an orbit number or word hint")
        for height in re.findall(r"(?i)\bheight\s+(\d+)\b", brief):
            if name != "EJ" or int(height) != 4:
                errors.append(f"{name}: brief names disallowed height {height}")
        if re.search(rf"(?<!\d){re.escape(seed_text)}(?!\d)", brief):
            errors.append(f"{name}: brief leaks ES seed")
        for hidden in ej_hidden:
            if hidden in brief:
                errors.append(f"{name}: brief leaks hidden EJ state {hidden!r}")
        for seed in ej_seeds:
            if re.search(rf"(?<!\d){re.escape(seed)}(?!\d)", brief):
                errors.append(f"{name}: brief leaks EJ seed")
    return errors


def check_tasks(doc: dict) -> list[str]:
    errors = []
    if doc.get("format") != TASKS_FORMAT or type(doc.get("version")) is not int:
        errors.append(f"tasks: the format is {TASKS_FORMAT} with a whole version")
    tasks = doc.get("tasks", [])
    ids = [task.get("id") for task in tasks]
    if ids != doc.get("order") or ids != [f"M{n}" for n in range(1, TASK_COUNT + 1)]:
        errors.append(f"tasks: the order is M1 to M{TASK_COUNT}, each once")
    if doc.get("run2_limits") != [3, 2]:
        errors.append("tasks: run 2 has half as many steps again as run 1, [3, 2] (owner, 31 December 2026)")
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
        if "run2" in task and ({*task["run2"]} != {"brief", "may_use", "passed"} or not all(task["run2"].values()) or len(task["run2"]["passed"]) != len(task["passed"])):
            errors.append(f"{name}: what is different in run 2 is its brief, what it may use and as many lines to pass")
        if "observed" in task and (not isinstance(task["observed"], list)
                                   or not all(isinstance(line, str) and line for line in task["observed"])):
            errors.append(f"{name}: observed is a list of non-empty lines")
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

    def __init__(self, doc: dict, table: Table, task: dict) -> None:
        self.doc, self.table, self.task, self.errors = doc, table, task, []
        self.operands: dict[str, dict] = doc.get("operands", {})
        self.gives: dict[str, str] = {}
        self.live: dict[str, tuple[str, str]] = {}  # a result that can end: its session and the command that made it
        self.dead: dict[str, str] = {}  # one that has ended: what ended it
        self.turns: dict[str, tuple[str, tuple]] = {}  # an entry that a turn returned: its session and the entry itself
        self.typed: list[str] = []
        self.imported: dict[str, set[tuple[str, str]]] = {}
        # The states with Jumble on. A state's name covers its mode, so an undo needs no care.
        self.jumbled = {(name, start["state"]) for name, start in doc["start"]["sessions"].items() if start.get("jumble")}
        self.sessions = {
            name: {"state": start["state"], "moves": [(entry, None) for entry in start["moves"]], "moves redo": [],
                   "layout": [(entry, None) for entry in start["layout"]], "layout redo": [], "exploring": False}
            for name, start in doc["start"]["sessions"].items()}
        # The sessions where nothing can be done now, with the reason; the open practice copy with the solve that it suspended;
        # and the session of the last completed step.
        self.shut = {name: "is not open" for name, start in doc["start"]["sessions"].items() if "opened_by" in start}
        self.copy: tuple[str, str] | None = None
        self.at = next(iter(self.sessions))
        # For each session its working orbit, None for the one of the start, and the roles that each orbit keeps.
        self.orbit: dict[str, int | None] = dict.fromkeys(self.sessions)
        self.roles: dict[str, dict[int | None, set[str]]] = {name: {} for name in self.sessions}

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
            if spec.get("given_by") == "brief" and not says(self.task, told(operand, spec)):
                self.errors.append(f"{name} {operand}: the brief of {self.task.get('id')} does not say {told(operand, spec)!r}")
        self.errors += [f"{name}{error}" for error in self.bound()]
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
            self.leave(step)
        steps = {(name, step.get("id"), step.get("command")) for step in self.doc["steps"]}
        self.errors += [f"{name} step {at}: the text's step with {command} is missing"
                        for script, at, command in CONFIRMED if script == name and (name, at, command) not in steps]
        for row in self.doc.get("must_fail", []):
            if row.get("fails_at") not in seen or not row.get("change"):
                self.errors.append(f"{name} {row.get('id')}: a broken copy names its change and the step where it fails")
        return self.errors

    def bound(self) -> list[str]:
        """What is wrong with the operands' names: each has one of its own, and the brief's and the task's objects match."""
        names = [operand.casefold() for operand in self.operands]
        errors = [f": two operands are named {operand!r}" for operand in sorted({n for n in names if names.count(n) > 1})]
        given = {operand: spec for operand, spec in self.operands.items()
                 if spec.get("given_by") == "brief"
                 or (spec.get("given_by") == "fixture" and called(operand, spec) is not None)}
        objects = {operand: called(operand, spec) for operand, spec in given.items()}
        named = self.task.get("named") or {}
        errors += [f" {operand}: {self.task.get('id')} names no {thing!r}" for operand, thing in objects.items()
                   if thing is not None and thing not in named]
        errors += [f": no operand stands for {thing!r}, which {self.task.get('id')} names" for thing in named
                   if thing not in objects.values()]
        if "the two logs" in named:
            logs = [operand for operand, thing in objects.items() if thing == "the two logs"]
            used = {spec["operand"] for step in self.doc.get("steps", [])
                    for spec in step.get("arguments", {}).values() if isinstance(spec, dict) and "operand" in spec}
            if len(logs) != 2 or not all(operand in used for operand in logs):
                errors.append(": M10 requires two distinct log operands, both used by steps")
            for operand in logs:
                val = self.operands[operand].get("value")
                if val not in M10_LOG_NAMES:
                    errors.append(f" {operand}: M10 log filename must be one of {sorted(M10_LOG_NAMES)}, got {val!r}")
            checked = [step.get("arguments", {}).get("file", {}).get("operand")
                       for step in self.doc.get("steps", [])
                       if step.get("command") == "file.log.check" and outcome(step) == "done"
                       and isinstance(step.get("arguments", {}).get("file"), dict)]
            if len(checked) != 2 or len(set(checked)) != 2 or set(checked) != set(logs):
                errors.append(": M10 requires two file.log.check steps naming different log files")
        for (one, spec), (other, second) in combinations(given.items(), 2):
            if spec["type"] == second["type"] and spec["value"] is not None and spec["value"] == second["value"]:
                errors.append(f": {one} and {other} are one {spec['type']}")
            elif (spec["type"] == second["type"] == "FileRef"
                  and isinstance(spec["value"], str) and isinstance(second["value"], str)
                  and spec["value"].casefold() == second["value"].casefold()):
                errors.append(f": {one} and {other} are one {spec['type']}")
        return errors

    def known(self, spec: dict | None) -> object:
        """The value of an argument, when the script has it."""
        spec = spec or {}
        return self.operands.get(spec.get("operand"), spec).get("value")

    def returned(self, step: dict) -> dict:
        """What the step's command returns here. A recording that is converted to source gives a source record, which is no
        draft and no word (rust/c600-command/src/layer/playback.rs)."""
        command = step.get("command")
        if command == "recording.convert" and self.known(step.get("arguments", {}).get("target")) != "draft":
            return {}
        if self.jumble_preview(step):
            return AWAITED if "awaits" in step else {}
        return RETURNS.get(command, {})

    def jumble_preview(self, step: dict) -> bool:
        """Whether the step is a preview with Jumble on, which only P4 brings."""
        here = self.where(step)
        return step.get("command") == "operation.preview" and here in self.sessions \
            and (here, self.sessions[here]["state"]) in self.jumbled

    def step(self, step: dict) -> list[str]:
        errors = [f"unknown field {field!r}" for field in sorted(set(step) - STEP_FIELDS)]
        disagrees = step.get("disagrees")
        if "disagrees" in step and (not isinstance(disagrees, dict) or not disagrees or set(disagrees) - set(DISAGREEING)
                                    or not all(isinstance(text, str) and text for text in disagrees.values())):
            return errors + [f"a disagreement names its field, one of {', '.join(DISAGREEING)}, and says what differs"]
        if sum(kind in step for kind in ("command", "act", "type")) != 1:
            return errors + ["a step is one command, one act or one typed text"]
        mark, needs = step.get("mark"), step.get("needs")
        if mark not in MARKS:
            errors.append(f"unknown mark {mark!r}")
        if needs is not None and needs not in PACKAGES or (needs is None) != (mark == "ok") and mark != "-":
            errors.append("a step that is not ok needs one package, and one that is ok needs none")
        if "type" in step and self.operands.get(step["type"], {}).get("type") != "Text":
            errors.append(f"no text operand is named {step['type']!r}")
        if "awaits" in step and not (self.jumble_preview(step) and needs == "P4"):
            errors.append("only a preview with Jumble on awaits P4")
        returned = self.returned(step)
        errors += [f"{step.get('command', 'an act')} returns no {result!r} of type {ty}"
                   for result, ty in step.get("gives", {}).items() if returned.get(result) != ty]
        if step.get("gives") and outcome(step) != "done":
            errors.append("only a completed step returns something")
        if step.get("answer") not in (None, "confirm", "cancel"):
            errors.append("an answer is confirm or cancel")
        elif outcome(step) == "cancelled" and step.get("answer") != "cancel":
            errors.append("a cancelled step was answered with cancel")
        elif outcome(step) == "done" and step.get("answer") == "cancel":
            errors.append("a completed step was not cancelled")
        if "to" in step and step.get("command") != "session.rollback":
            errors.append("only a rollback names an entry")
        row, arguments = None, {}
        if "command" in step:
            row, arguments, found = self.row(step)
            errors += found
        elif mark in ("S", "R", "D"):
            errors.append(f"an act has no command row, so its mark is not {mark}")
        key = step.get("key")
        if key and "command" in step and (key, step["command"]) not in self.table.keys and "key" not in (disagrees or {}):
            errors.append(f"the frozen key map does not give {key} to {step['command']}")
        if row is not None:
            for name, spec in step.get("arguments", {}).items():
                if name not in arguments:
                    errors.append(f"{step['command']} has no argument {name!r}")
                else:
                    errors += self.argument(step, name, arguments[name], spec)
            errors += self.missing(step, arguments)
            named = self.task.get("named") or {}
            if (step.get("command") == "research.check.run" and outcome(step) == "done"
                    and "the archive manifest" in named and "the claim files" in named):
                has_import = any(called(m, self.operands[m]) == "the archive manifest"
                                 and called(c, self.operands[c]) == "the claim files"
                                 for m, c in self.imported.get(self.where(step), set()))
                if not has_import:
                    errors.append("research.check.run requires an earlier completed research.archive.import "
                                  "of the named manifest and claim files in this session")
        return errors + self.expectation(step, row)

    def where(self, step: dict) -> str:
        """The step's session; the first one when the step names none."""
        return step.get("in") or next(iter(self.sessions))

    def end(self, why: str, ended) -> None:
        """Ends each live result for which `ended(result, session, command)` holds."""
        for result, (session, command) in list(self.live.items()):
            if ended(result, session, command):
                self.dead[result] = why
                del self.live[result]

    def leave(self, step: dict) -> None:
        """What a step leaves for the later ones: its results if it completed, without those that it ended (LIVES)."""
        command, here, arguments = step.get("command"), self.where(step), step.get("arguments", {})
        # A preview is one step's: with it end all the results of that step.
        named = [spec["from"].split(".")[0] for spec in arguments.values() if isinstance(spec, dict) and "from" in spec]
        if outcome(step) == "refused" and step["expect"].get("code") not in SPARED:
            self.end("its use was refused", lambda result, _, maker: maker in PREVIEWS and result.split(".")[0] in named)
        if outcome(step) != "done" or here not in self.sessions:
            return
        if command == "session.practice" and self.copy is None:
            self.copy = here, self.at
            self.shut.pop(here, None)
            self.shut[self.at] = "is suspended"
        elif command == "session.practice":
            copy, solve = self.copy
            self.copy = None
            self.shut.pop(solve, None)
            self.shut[copy] = "is not open"
        self.at = here
        if command in ROLES:
            role = self.known(arguments.get("role")) or "target"
            self.roles[here].setdefault(self.orbit[here], set()).add(role)
        elif command == "orbit.switch":
            self.orbit[here] = self.known(arguments.get("orbit"))
        if "type" in step:
            self.typed.append(str(self.operands.get(step["type"], {}).get("value")))
        if command == "operation.preview.cancel":
            self.end("it was cancelled", lambda result, _, maker: maker in PREVIEWS and result.split(".")[0] in named)
        elif command == "app.exit" or step.get("act", "").startswith("start "):
            self.end("the program was restarted", lambda *_: True)
            self.imported.clear()
            for session in self.sessions.values():
                session["exploring"] = False
        else:
            if command == "research.archive.import":
                manifest = arguments.get("manifest", {}).get("operand") if isinstance(arguments.get("manifest"), dict) else None
                members = arguments.get("members", {}).get("operand") if isinstance(arguments.get("members"), dict) else None
                if manifest in self.operands and members in self.operands:
                    self.imported.setdefault(here, set()).add((manifest, members))
            self.end(f"a later {command} ended it", lambda _, session, maker: session == here and command in LIVES[maker])
            if self.table.rows.get(command, {}).get("kind") == "commit" and command not in LAYOUT_ROWS:
                self.end("the state changed", lambda _, session, maker: session == here and maker not in PREDICATES)
        for result, ty in step.get("gives", {}).items():
            result = f"{step.get('id')}.{result}"
            self.gives[result] = ty
            if command in LIVES:
                self.live[result] = (here, command)
            if ty == "JournalEntry" and self.sessions[here]["moves"]:
                self.turns[result] = (here, self.sessions[here]["moves"][-1])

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
        disagrees = step.get("disagrees", {})
        if "undo" in step and "undo" not in disagrees:
            errors.append("a step states an undo class for a draft row, or says how it disagrees with the table")
        gate = "confirm" in row["gates"]
        due = gate
        if command == "orbit.switch":
            due, to = self.unsets(step), self.known(step.get("arguments", {}).get("orbit"))
            if self.orbit.get(self.where(step)) is None and to != self.start(step).get("orbit_not"):
                errors.append("the start does not say that its working orbit is another one")
        if due != gate and "answer" not in disagrees:
            errors.append(f"{command}: the table's confirm gate and the text differ, and the step does not say so")
        if outcome(step) != "refused" and due != (step.get("answer") is not None):
            errors.append("a confirmation is due, and the step has no answer to it" if due else
                          "no confirmation is due, and the step answers one")
        arguments = {name: NARROWER.get((command, name), ty) for name, ty in row["arguments"].items() if ty != "UserActionToken"}
        return row | {"undo": step.get("undo", row["undo"])}, arguments, errors

    def start(self, step: dict) -> dict:
        """What the start state says of the step's session."""
        return self.doc["start"]["sessions"].get(self.where(step), {})

    def unsets(self, step: dict) -> bool:
        """Whether the product asks before this switch of the working orbit: one to another orbit, made on the rail, that would
        leave a role unset which is set now. The host has no such row yet, so the condition is the shell's: `UnsetBy` in
        tools/looklab/app/Chrome/Model/Solving.cs, line 299, which `Choose` in Chrome/Ui/OrbitRail.cs, line 74, asks by. A
        switch that is typed is not asked."""
        now, to = self.orbit.get(self.where(step)), self.known(step.get("arguments", {}).get("orbit"))
        kept = self.roles.get(self.where(step), {})
        return step.get("on") == RAIL and to != now and bool(kept.get(now, set()) - kept.get(to, set()))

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
            if operand["type"] in MADE and (self.doc.get("id"), operand["type"]) not in PROVIDED:
                errors.append(f"{name}: a {operand['type']} comes only from a step that returns it")
            if operand["type"] == "ExportedCommand" and not any(
                    re.search(rf"\bexport command {re.escape(str(operand['value']))}\b", text) for text in self.typed):
                errors.append(f"{name}: no typed text exports the command {operand['value']!r}")
            if owner == "brief":
                there = told_there(step["command"], name, given, operand)
                if not says(self.task, there):
                    errors.append(f"{name}: the brief of {self.task.get('id')} does not say {there!r}")
                elif there == BUFFERS != told(given, operand):
                    errors.append(f"{name}: {given} is not what the brief calls {there!r}")
                elif there == BUFFERS and given != self.known(step["arguments"].get("role")):
                    errors.append(f"{name}: {given} is not the place of the role {self.known(step['arguments'].get('role'))!r}")
        else:
            result = self.gives.get(given)
            if result is None:
                return [f"{name}: no earlier step gives {given!r}"]
            if outcome(step) != "refused":
                if given in self.dead:
                    errors.append(f"{name}: {given} is dead: {self.dead[given]}")
                elif self.live.get(given, (self.where(step),))[0] != self.where(step):
                    errors.append(f"{name}: {given} belongs to the session {self.live[given][0]!r}")
            if "pick" in spec:
                rows = re.fullmatch(r"List<(\w+)>", result)
                result = rows[1] if rows else f"{result}, which is no list"
                picker = self.operands.get(spec["pick"], {})
                if spec["pick"] != "last" and picker.get("given_by") != "script":
                    errors.append(f"{name}: a row is picked by the script, not {spec['pick']!r}")
                elif spec["pick"] != "last" and picker["type"] != result:
                    errors.append(f"{name}: {spec['pick']} is a {picker['type']} and picks no {result}")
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
        session = self.sessions.get(self.where(step))
        if session is None:
            return [f"unknown session {step['in']!r}"]
        here = self.where(step)
        if step.get("command") == "session.practice" and expect["outcome"] == "done":
            wrong = self.practice(step)
        else:
            wrong = f"the session {here!r} {self.shut[here]}" if here in self.shut else None
        if wrong:
            return [wrong]
        errors = self.play(session, step, row) if row and expect["outcome"] == "done" else []
        after = {"state": session["state"]} | {
            name: [session[name][-1][0] if session[name] else None, session[f"{name} redo"][-1][0] if session[f"{name} redo"] else None]
            for name in ("moves", "layout")}
        return errors + [f"expects {name} {expect[name]}, but the steps so far leave {now}" for name, now in after.items()
                         if expect[name] != now]

    def practice(self, step: dict) -> str | None:
        """What is wrong with a completed session.practice. It opens a practice copy beside the session of the last step; while
        one is open it goes back to the solve that the copy suspended, by the two names that the host's status gives under
        `practice` (`leave` in renderer/bridge/host/src/lifecycle.rs). The solve rested, so its histories are as they were."""
        given = {name: spec.get("program") for name, spec in step.get("arguments", {}).items()}
        if self.copy is None:
            if self.start(step).get("opened_by") != step.get("id"):
                return "session.practice opens a session whose start names this step"
            if given != {"fixture": "present state", "session": "practice session"}:
                return "an opening names the present state and a new practice session"
        elif self.where(step) != self.copy[1]:
            return f"the way back leads to {self.copy[1]!r}"
        elif given != {"fixture": "practice fixture", "session": "suspended solve"}:
            return "the way back names the suspended solve and the practice fixture"
        return None

    def play(self, session: dict, step: dict, row: dict) -> list[str]:
        """Plays a completed command on its session. An entry is (name, (state before, state after)); an entry of the start
        state has no states, because taking it back would undo a prepared action (G3)."""
        command, expect = step["command"], step["expect"]
        if command == "explore.set":
            session["exploring"] = self.known(step.get("arguments", {}).get("on")) is not False
            return []
        if command == "session.practice":
            return []  # an opening's entry is the copy's first one, below the prepared turns; the way back leaves the solve's alone
        if session["exploring"] and row["kind"] == "commit" and command not in LAYOUT_ROWS:
            return ["commits are paused while exploration is on"]
        history = "layout" if row["undo"] == "layout" else "moves"
        done, redo = session[history], session[f"{history} redo"]
        if command in ("session.undo", "layout.undo", "session.redo", "layout.redo"):
            return self.walk(session, history, "undo" if command.endswith("undo") else "redo", 1)
        if command == "session.rollback":
            return self.rollback(session, step)
        if command == "session.undo.partial":
            wrong = self.partial(done, step, self.where(step))
            if wrong:
                return [wrong]
        if row["undo"] == "none":
            return []
        name = expect[history][0]
        if name is None or name in [entry[0] for entry in done]:
            return [f"the command writes one entry of the {history} history, and the step names none"]
        before = session["state"]
        if row["kind"] == "commit":
            session["state"] = expect["state"]
            here = self.where(step)
            if command == "jumble.on" or (here, before) in self.jumbled and command != "jumble.off":
                self.jumbled.add((here, expect["state"]))
        done.append((name, (before, session["state"])))
        redo.clear()
        return []

    @staticmethod
    def walk(session: dict, history: str, way: str, count: int) -> list[str]:
        """Takes `count` ordinary undo or redo steps of one history."""
        done, redo = session[history], session[f"{history} redo"]
        source, target, side = (done, redo, 0) if way == "undo" else (redo, done, 1)
        if not count or len(source) < count:
            return ["there is nothing to undo or redo"]
        for _ in range(count):
            if source[-1][1] is None:
                return ["it takes back a prepared action (G3)"]
            entry = source.pop()
            target.append(entry)
            if history == "moves":
                session["state"] = entry[1][side]
        return []

    def rollback(self, session: dict, step: dict) -> list[str]:
        """One rollback is so many undo or redo steps, to the state just after the entry `to`, or to the session's start
        when that is null. It writes no entry of its own (the row's note; ADR-D01.15)."""
        if "to" not in step:
            return ["a rollback names the entry it goes to"]
        done, redo = ([entry[0] for entry in session[name]] for name in ("moves", "moves redo"))
        goal = step["to"]
        if goal in redo:
            return self.walk(session, "moves", "redo", len(redo) - redo.index(goal))
        if goal is not None and goal not in done:
            return [f"there is no entry {goal!r}"]
        errors = self.walk(session, "moves", "undo", len(done) - (done.index(goal) + 1 if goal is not None else 0))
        if not errors and session["moves"] and session["moves"][-1][1] is None:
            errors = ["its target is a prepared action (G3)"]
        return errors

    def partial(self, done: list, step: dict, here: str) -> str | None:
        """What is wrong with a partial undo {entry, move}. The head has to be that entry with more than `move` of its moves
        applied (rust/c600-command/src/layer.rs), and the row's note says that it is a new entry, which one undo takes back.
        A menu item is a word of one or more letters, so no script knows how many moves its turn has. Only 0 is certain,
        which goes back to the entry's start; a second partial undo of the same entry then has nothing to take back."""
        arguments, head = step.get("arguments", {}), done[-1] if done else (None, None)
        entry, keep = self.turns.get(arguments.get("entry", {}).get("from")), self.known(arguments.get("move"))
        if entry is None:
            return "a partial undo of an unknown entry: it names one that an earlier turn returned"
        if entry[0] != here or entry[1] is not head:
            return f"the head {head[0]!r} is not the entry {entry[1][0]!r} of that turn"
        if keep != 0:
            return f"whether the entry has more than {keep} moves is unknown"
        return None if step["expect"]["state"] == head[1][0] else f"it goes back to {head[1][0]!r}"


def waiting(script: dict) -> dict[str, list[str]]:
    """The packages the script still waits for, each with its steps."""
    found: dict[str, list[str]] = {}
    for step in script["steps"]:
        if step.get("needs"):
            found.setdefault(step["needs"], []).append(step["id"])
    return {package: found[package] for package in PACKAGES if package in found}


# ---- what may not leak -------------------------------------------------------------------------------------------------

# What a text may call an operand of a type, beside the operand's own name, and what may stand between that and the number.
TURNS = "item|letter|rotation|turn|twist"
NOUNS = {"CapId": "cap", "OrbitId": "orbit", "CellId": "cell", "PieceId": "piece", "PositionId": "position|place",
         "PinnedMenuLetter": TURNS, "ExactRotationRef": TURNS}
JOIN = r"[\"'\s:=#(_-]*(?:(?:number|no\.?|nr\.?|id|index|is|at)[\"'\s:=#(]+)*"


def patterns(name: str, value: object, ty: str = "") -> list[str]:
    """The ways a text can hold an operand: a number only beside what it counts (`cap 0`, `cap #0`, `"cap": 0`, `the 0th
    cap`), a menu item also by its angle, a word as a list, a text whole, and each line of a longer text."""
    field = re.escape(name.rsplit(".", 1)[-1])
    nouns = "|".join(sorted({field, *NOUNS.get(ty, field).split("|")}))
    if isinstance(value, int):
        found = [rf"(?i)\b(?:{nouns})s?{JOIN}{value}\b", rf"(?i)\b{value}(?:st|nd|rd|th)\s+(?:menu\s+)?(?:{nouns})\b"]
        if ty == "CapId":
            found.append(rf"(?i)\b(?:{nouns})s?{JOIN}C{value + 1}\b")
        if ty in ("PinnedMenuLetter", "ExactRotationRef") and 0 < value < len(angles()):
            found.append(rf"(?i)\b{angles()[value]}[\s-]*(?:degrees?\b|deg\b|\u00b0)")
        return found
    if isinstance(value, list) and all(isinstance(item, int) for item in value):
        numbers = r"\s*(?:,|and|then|\s)\s*".join(rf"\+?{item}" if item > 0 else str(item) for item in value)
        return [rf"(?i)(?:\[\s*|\b(?:{nouns}|word|letter|move|turn|twist)s?{JOIN}){numbers}(?!\w)"]
    if isinstance(value, (list, dict)):
        return [found for item in (value.values() if isinstance(value, dict) else value) for found in patterns(name, item)]
    lines = [line.strip() for line in str(value).splitlines()]
    return [rf"(?<!\w){re.escape(line)}(?!\w)" for line in lines if len(line) >= 12 or len(lines) == 1]


PLAIN = ("mine",)  # a name that a reference script chose, and that is an ordinary word in any text: nobody learns a solution from it


def solution(script: dict) -> dict[str, list[str]]:
    """The operands that the reference chose in the solver's place, with the forms in which a text would give them away."""
    return {name: patterns(name, spec["value"], spec["type"]) for name, spec in script["operands"].items()
            if spec["given_by"] == "script" and spec["value"] is not None and spec["value"] not in PLAIN}


def leaks(script: dict, text: str, public: frozenset[str] = frozenset()) -> list[str]:
    """The solution operands of `script` that `text` holds; `public` are forms that a brief of the benchmark gives itself."""
    return [f"{script['id']} {name}" for name, forms in solution(script).items()
            if any(form not in public and re.search(form, text) for form in forms)]


def public_forms(scripts: list[dict]) -> frozenset[str]:
    return frozenset(form for script in scripts for name, spec in script["operands"].items()
                     if spec["given_by"] == "brief" and spec["value"] is not None
                     for form in patterns(name, spec["value"], spec["type"]))


def check_leaks(tasks: dict, scripts: list[dict], folder: Path = HERE) -> list[str]:
    """No solution stands in a file that leaves this folder's private side, and none at all in what its own solver sees. The
    patterns find a number or a text; a hint in other words is for the reader who renews the digest."""
    errors, public = [], public_forms(scripts)
    prompt = (folder / "solver_prompt.md").read_text(encoding="utf-8")
    seed_text = str(es_seed())
    for name in ("tasks.json", "long_units.json", "packet.md", "solver_prompt.md", "handover.md", "tools.json"):
        path = folder / name
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        errors += [f"{name} gives away {found}" for script in scripts for found in leaks(script, text, public)]
        if re.search(rf"(?<!\d){re.escape(seed_text)}(?!\d)", text):
            errors.append(f"{name} gives away the ES seed")
    long_units = load((folder if (folder / "long_units.json").is_file() else HERE) / "long_units.json")
    for name, digest in digests(tasks, prompt, long_units).items():
        if SEEN.get(name) != digest:
            what = f"what the solver of {name} sees" if name.startswith("M") or name.removesuffix(" run2") in LONG_IDS else f"the {name}"
            errors.append(f"{what} has changed: read it for a hint at a solution, then renew SEEN[{name!r}] to {digest}")
    for run, script in ((run, script) for run in LONG_RUNS for script in scripts):
        for task in (task for task in of_run(tasks, run)["tasks"] if task["id"] == script["task"]):
            seen = json.dumps(solver_view(task), ensure_ascii=False) + prompt
            errors += [f"the solver of {script['task']} sees {found}" for found in leaks(script, seen)]
            # However it is worded, a number in the task's own words is one that the brief gives.
            given = {number for spec in script["operands"].values() if spec["given_by"] == "brief"
                     for number in re.findall(r"\d+", str(spec["value"] + 1 if spec["type"] in FROM_C1 and isinstance(spec.get("value"), int) else spec["value"]))}
            errors += [f"the solver of {script['task']} sees the number {number}, which the brief does not give"
                       for number in re.findall(r"\d+", task["brief"] + json.dumps(task.get("named"))) if number not in given]
    return errors


def load_all(folder: Path = HERE) -> tuple[dict, list[dict]]:
    paths = sorted((folder / "scripts").glob("*.json"), key=lambda path: (len(path.stem), path.stem))
    return load(folder / "tasks.json"), [load(path) for path in paths]


def check_all(tasks: dict, scripts: list[dict], table: Table) -> list[str]:
    errors = check_tasks(tasks)
    if sorted(script.get("task") for script in scripts) != sorted(tasks["order"]):
        errors.append("every task has exactly one script")
    by_id = {task.get("id"): task for task in tasks["tasks"]}
    for script in scripts:
        errors += Script(script, table, by_id.get(script.get("task"), {})).check()
        planned = [row["id"] for row in tasks["checks"] if row["on"] == script["task"]]
        if [row["id"] for row in script.get("companions", [])] != planned:
            errors.append(f"{script['id']}: its companion checks are {planned}")
    return errors


def main() -> int:
    tasks, scripts = load_all()
    table = Table()
    errors = check_all(tasks, scripts, table) + check_long(load_long(), table) + check_long(load_long(run="run2"), table) + check_leaks(tasks, scripts)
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
    print("\nResults that no engine returns yet")
    for script in scripts:
        for step in script["steps"]:
            if step.get("awaits"):
                print(f"  {script['id']} step {step['id']}: {step['awaits']}")
    print("\nWhere the text and the source disagree (the text is kept)")
    for script in scripts:
        for step in script["steps"]:
            for field, text in step.get("disagrees", {}).items():
                print(f"  {script['id']} step {step['id']}, {field}: {text}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
