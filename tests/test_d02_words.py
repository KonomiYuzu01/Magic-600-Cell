"""ADR-D02.43 (build step B27): every term of art in D02's words is a glossary row or one of the record's requested
additions; never builds or launches anything.

D02's words are what its surfaces show: Look Lab's jumble-words.json (sentences, names, synonyms, row display names
and the build's own words), the draft rows' labels in command-rows-d02.json and the held seat entries' labels in
keymap.json. The rows' notes are help prose that K2 replaces, so they are not read. Each word is read, longest phrase
first, as one of these:

- a glossary row (LP4-11's terms.json, by its term or an alias, a plural included), through build.py's own index;
- one of the eleven additions ADR-D02 section 15 requests (PENDING_TERMS), until the glossary has the row;
- a reading of one glossary row that D02's words use (READINGS), or a homonym's sense in D02 (CONTEXT_SENSE);
- a proper name (NAMES), a placeholder variable (VARIABLES), or a plain word (PLAIN_WORDS).

A plain word is ordinary English or general geometry, never a glossary name. A word that is none of these fails the
check: it is a term of art the glossary lacks, and it needs a row or a request. Every list here must be used.

TypedCapsTest reads what the shell's scripts and drivers type. A person types a cap by its cell, C1 to C600 (owner,
24 December 2026), and a script types what a person types, so a bare number in the cap's place of a typed row fails
the check here and not first in a window. An argument that goes to the host as JSON keeps the cap's ID.
"""
from __future__ import annotations

import ast
import importlib.util
import json
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"
GLOSSARY = ROOT / "docs" / "progress" / "1.0" / "glossary"
ADR = ROOT / "docs" / "architecture" / "1.0" / "design" / "adr" / "ADR-D02-jumble-research.md"

# ADR-D02 section 15: the glossary additions the record requests that have no row yet, with their levels. A term leaves
# this list when the glossary gets its row; all eleven got theirs on 24 December 2026.
PENDING_TERMS: dict[str, str] = {}

# D02's readings of one glossary row each: the words on the left name the row on the right.
READINGS = {
    "jumble": "Jumble on and Jumble off",  # the mode's own name, as in "Jumble entry slot"
    "jumble on": "Jumble on and Jumble off",
    "jumble off": "Jumble on and Jumble off",
    "F_c": "Floor",  # the floor of cap c, beside N_c
    "ΔN": "N",  # the change in N a repair or a twist makes
    "Δu": "u",
    "Δn_h": "Height counts",  # the change in the height counts
    "rev": "Revision",
    "derived": "Derived state",  # the research verdict: the state is derived
    "reachability": "Reachability claim",  # "reachability open": the derived state's claim is open
}

# Homonyms without a bare sense: the sense D02's words use.
CONTEXT_SENSE = {
    "twist": ("Twist, jumbling puzzle", "D02 shows the jumbled puzzle's twists"),
    "projection": ("Display projection", "Global's projection chain (ADR-D02.8) is the display projection's"),
    "covers": ("Cap cover", "the Cap covers section's caption"),
}

NAMES = {
    "600-cell-full": "the puzzle's model profile",
    "hopf": "Heinz Hopf: the Hopf rings are the Hopf fibration's great circles",
    "global": "the name of the first view",
    "f1": "the key that opens the command palette (Local's default-cap hint names it)",
}

# Placeholder letters in the words' templates (k of n, x d, y z); case matters, so N stays the glossary's N.
VARIABLES = set("dijkmnprxyz")

PLAIN_WORDS = {
    "a", "above", "after", "and", "antipode", "applicable", "apply", "are", "at", "beside", "by", "byte", "bytes",
    "card", "certifies", "chain", "checked", "checker", "clear", "click", "clip", "compare", "context", "covered", "cut", "declare", "differs",
    "does", "entry", "equal", "export", "exposed", "face", "faces", "fails", "file", "first", "focus", "follow", "free", "from", "hold",
    "holds", "holes", "in", "input", "into", "it", "last", "least", "live", "look", "lowers", "map", "mark",
    "marks", "mode", "model", "name", "need", "needs", "neighbour", "neighbours", "no", "none", "not", "numbered", "of", "on", "one",
    "only", "or", "output", "pairs", "palette", "part", "pass", "pin", "pinned", "predicted", "preset", "radius", "raw", "read",
    "re-executed", "record", "reference", "refuse", "refused", "replayed", "reproduced", "research", "revert", "reviewed",
    "ring", "rings", "row", "run", "save", "scene", "search", "set", "sheet", "shell", "simulation", "slice", "slot", "slots", "solving",
    "split", "stage", "start", "state", "step", "swap", "the", "this", "tint", "to", "tried", "try", "tuning", "turn",
    "un-name", "unavailable", "unpin", "use", "uses", "whole", "within", "selector", "columns", "wrap",
}

TOKEN = re.compile(r"[\w]+(?:[-'’][\w]+)*")
PLACEHOLDER = re.compile(r"<[^<>]*>")


def build_module():
    spec = importlib.util.spec_from_file_location("glossary_build", GLOSSARY / "build.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def load(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def shown_words() -> list[tuple[str, str]]:
    """(where, text) for every word D02's surfaces show."""
    words = load(DESIGN / "jumble-words.json")
    out = [("sentence " + s["id"], s["text"]) for s in words["sentences"]]
    out += [("name " + n["id"], n["text"]) for n in words["names"]]
    out += [("synonym of " + k, v) for k, vs in words["synonyms"].items() for v in vs]
    out += [("row " + k, v) for k, v in words["rows"].items()]
    out += [("built " + b["id"], b["text"]) for b in words.get("built", [])]
    rows = load(DESIGN / "command-rows-d02.json")
    out += [("label " + c["id"], c["label"]) for c in rows["commands"]]
    keymap = load(DESIGN / "keymap.json")
    out += [("seat " + str(h["seat"]), h["label"]) for h in keymap.get("seats", {}).get("held", [])]
    return out


def tokens(text: str) -> list[str]:
    found = []
    for t in TOKEN.findall(PLACEHOLDER.sub(" ", text)):
        t = re.sub(r"['’]s$", "", t)
        if not t.isdigit():
            found.append(t)
    return found


def symbolic(token: str) -> bool:
    """A symbol whose case matters: one letter, or one with an underscore or a non-Latin letter."""
    return len(token) == 1 or "_" in token or any(not ("a" <= c.lower() <= "z" or c.isdigit() or c in "-'") for c in token)


def singular(word: str) -> list[str]:
    forms = [word]
    if word.endswith("es"):
        forms.append(word[:-2])
    if word.endswith("s"):
        forms.append(word[:-1])
    return forms


class Reader:
    def __init__(self):
        self.build = build_module()
        self.doc = self.build.load()
        self.index = self.build.index(self.doc)
        self.by_id = {t["id"]: t for t in self.doc["terms"]}
        self.exact = {}
        for t in self.doc["terms"]:
            for name in [t["term"]] + list(t.get("aliases", [])):
                self.exact.setdefault(name, set()).add(t["id"])
        self.pending = {p.lower() for p in PENDING_TERMS}
        self.used: dict[str, set] = {"pending": set(), "readings": set(), "sense": set(), "names": set(), "plain": set()}

    def phrase(self, parts: list[str]) -> str | None:
        """The reading of these tokens as one phrase, or None; an ambiguous glossary name raises."""
        joined = " ".join(parts)
        if len(parts) == 1 and symbolic(parts[0]):
            for form in singular(joined):
                if form in READINGS:
                    self.used["readings"].add(form)
                    return "reading:" + READINGS[form]
                if form in self.exact:
                    return "glossary:" + ",".join(sorted(self.exact[form]))
            return None
        for form in singular(joined.lower()):
            if form in self.pending:
                self.used["pending"].add(form)
                return "pending:" + form
            if form in READINGS:
                self.used["readings"].add(form)
                return "reading:" + READINGS[form]
            ids = self.index.get(form)
            if ids:
                if len(ids) == 1:
                    return "glossary:" + ids[0]
                if form in CONTEXT_SENSE:
                    self.used["sense"].add(form)
                    return "sense:" + CONTEXT_SENSE[form][0]
                raise ValueError(f"'{joined}' is an ambiguous glossary name ({', '.join(sorted(ids))}); name its sense in CONTEXT_SENSE")
        return None

    def read(self, text: str) -> list[str]:
        """The words of one text that are none of the kinds above."""
        parts = tokens(text)
        unknown = []
        i = 0
        while i < len(parts):
            for n in range(min(4, len(parts) - i), 0, -1):
                if self.phrase(parts[i:i + n]) is not None:
                    i += n
                    break
            else:
                word = parts[i]
                low = word.lower()
                if low in NAMES:
                    self.used["names"].add(low)
                elif len(word) == 1 and word in VARIABLES:
                    pass
                elif low in PLAIN_WORDS:
                    self.used["plain"].add(low)
                else:
                    unknown.append(word)
                i += 1
        return unknown


def requested_additions() -> dict[str, str]:
    """Section 15's glossary additions as written in the record: term -> level."""
    text = " ".join(ADR.read_text(encoding="utf-8").split())
    match = re.search(r"\*\*Glossary \(LP4-11's file\):\*\* (\w+) additions \(([^()]*)\)", text)
    if not match:
        raise AssertionError("ADR-D02 section 15 has no glossary additions line")
    found = {}
    for group in match.group(2).split(";"):
        names, level = group.strip().rsplit(" at ", 1)
        for name in names.split(","):
            found[name.strip()] = level.strip()
    return found


class D02WordsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.reader = Reader()
        cls.words = shown_words()
        cls.unknown = {where: cls.reader.read(text) for where, text in cls.words}

    def test_every_term_of_art_is_a_glossary_row_or_requested(self):
        missing = {where: words for where, words in self.unknown.items() if words}
        self.assertEqual(missing, {}, "words that are no glossary row, request, reading, name or plain word")

    def test_pending_terms_are_the_records_requests_not_yet_rows(self):
        requested = requested_additions()
        self.assertEqual(len(requested), 11, requested)
        for term, level in PENDING_TERMS.items():
            self.assertEqual(requested.get(term), level, f"{term} is not requested at {level} in section 15")
        names = self.reader.index
        for term, level in requested.items():
            if term in PENDING_TERMS:
                self.assertFalse(term.lower() in names, f"{term} is a glossary row now: move it out of PENDING_TERMS")
            else:
                self.assertTrue(term.lower() in names, f"section 15 requests {term}, which is neither pending nor a row")
                row = self.reader.by_id[names[term.lower()][0]]
                self.assertEqual((row["term"], row["level"]), (term, level), f"{term}'s row is not the one section 15 requests")

    def test_readings_and_senses_name_one_row_each(self):
        terms = {t["term"]: t["id"] for t in self.reader.doc["terms"]}
        for word, term in READINGS.items():
            self.assertIn(term, terms, f"the reading of '{word}' names no glossary row")
            self.assertFalse(word.lower() in self.reader.index, f"'{word}' is a glossary name itself; drop its reading")
        for word, (sense, _why) in CONTEXT_SENSE.items():
            ids = self.reader.index.get(word, [])
            self.assertGreater(len(ids), 1, f"'{word}' is not an ambiguous glossary name")
            self.assertIn(terms.get(sense), ids, f"{sense} is not a sense of '{word}'")

    def test_plain_words_and_names_are_no_glossary_names(self):
        for word in sorted(PLAIN_WORDS | set(NAMES)):
            self.assertFalse(word in self.reader.index, f"'{word}' is a glossary name, not a plain word")
            self.assertFalse(word in self.reader.pending, f"'{word}' is a requested term, not a plain word")

    def test_every_list_entry_is_used(self):
        self.assertEqual(sorted(set(READINGS) - self.reader.used["readings"]), [])
        self.assertEqual(sorted(set(CONTEXT_SENSE) - self.reader.used["sense"]), [])
        self.assertEqual(sorted(set(NAMES) - self.reader.used["names"]), [])
        self.assertEqual(sorted(PLAIN_WORDS - self.reader.used["plain"]), [])

    def test_the_check_refuses_an_unknown_term_and_an_unnamed_sense(self):
        reader = Reader()
        self.assertEqual(reader.read("Holonomy of the cap"), ["Holonomy"])
        with self.assertRaises(ValueError):
            reader.read("level")
        self.assertEqual(reader.read("Seat 3 · N_c of cap 7 · Straddlers"), [])


SHELL = ROOT / "renderer" / "shell"
LOOKLAB = ROOT / "tools" / "looklab"
# The rows whose typed argument begins with a cap, and the piece filter's fields that take one.
CAP_ROWS = ("jumble.cap.name", "card.pin", "grip.select")
CAP_FIELDS = ("inside-a-cap", "straddler", "rim")
PROMPT = "jumble.cap.name"  # typed without its cap, this row opens the cap prompt, whose field takes the next text
CELL = re.compile(r"[Cc][1-9][0-9]{0,2}(?:\s|$)")
HOLE = "\0"  # an f-string's value whose text the source does not give
BARE = re.compile(rf"(?<![\w.-])(?:{'|'.join(map(re.escape, CAP_ROWS + CAP_FIELDS))})\s+(?:cap\s+)?[0-9{HOLE}][^\s\"'`,;]*")
CALLED = re.compile(rf"\"(?:{'|'.join(map(re.escape, CAP_ROWS))})\"\s*,\s*\"[0-9][^\"]*\"")


def bare_in(text: str) -> list[str]:
    """The typed rows and filter fields in one text that name their cap by a bare number."""
    return [found.replace(HOLE, "{}") for found in BARE.findall(text)]


def bare_argument(row: object, argument: object) -> list[str]:
    """The typed argument of a script step's row, when it is no cell; a JSON object is the host's form, with IDs."""
    if row not in CAP_ROWS or isinstance(argument, dict) or isinstance(argument, str) and argument.lstrip().startswith("{"):
        return []
    return [] if isinstance(argument, str) and CELL.match(argument) else [f"{row} {argument}".replace(HOLE, "{}")]


def bare_in_prompt(said: list[str]) -> list[str]:
    """Said steps in order ("text ...", "chord ..."): what is typed into the cap prompt while it is open."""
    found, is_open = [], False
    for step in said:
        kind, _, value = step.partition(" ")
        if kind == "text" and is_open and value[:1].isdigit():
            found.append(f"the cap prompt: {value}")
        if kind == "text":
            is_open = value.removeprefix(">").strip() == PROMPT
        elif kind == "chord" and value == "Escape":
            is_open = False
    return found


def bare_in_json(value: object) -> list[str]:
    """Every bare cap that a script file types: in its texts, its steps' arguments and the cap prompt."""
    if isinstance(value, str):
        return bare_in(value)
    if isinstance(value, list):
        said = [f"{kind} {step[kind]}" for step in value if isinstance(step, dict) for kind in ("text", "chord") if kind in step]
        return [found for item in value for found in bare_in_json(item)] + bare_in_prompt(said)
    if isinstance(value, dict):
        found = [bad for item in value.values() for bad in bare_in_json(item)]
        if "argument" in value:
            found += bare_argument(value.get("command", value.get("op")), value["argument"])
        if re.match(r"cap [0-9]", str(value.get("click_text", ""))):
            found.append(f"click_text {value['click_text']}")
        return found
    return []


def written(node: ast.AST) -> str | None:
    """A Python string as its source writes it: an f-string's values are holes, except a call of the cell's namer."""
    if isinstance(node, ast.Constant):
        return node.value if isinstance(node.value, str) else None
    if isinstance(node, ast.JoinedStr):
        return "".join(part.value if isinstance(part, ast.Constant) else "C1" if named(part.value) else HOLE for part in node.values)
    return "C1" if named(node) else None


def named(node: ast.AST) -> bool:
    return isinstance(node, ast.Call) and getattr(node.func, "id", getattr(node.func, "attr", "")) == "cell_name"


def bare_in_python(source: str) -> list[str]:
    """Every bare cap that a driver types: in its strings, its literal steps and its lists of said steps."""
    tree, found = ast.parse(source), []
    parts = {id(part) for node in ast.walk(tree) if isinstance(node, ast.JoinedStr) for part in node.values}
    for node in ast.walk(tree):
        if isinstance(node, (ast.Constant, ast.JoinedStr)) and id(node) not in parts and (text := written(node)) is not None:
            found += [f"line {node.lineno}: {bad}" for bad in bare_in(text)]
        elif isinstance(node, ast.List):
            said = [text for item in node.elts if (text := written(item)) is not None]
            found += [f"line {node.lineno}: {bad}" for bad in bare_in_prompt(said)]
        elif isinstance(node, ast.Dict):
            row = {written(key): value for key, value in zip(node.keys, node.values) if key is not None}
            if "argument" in row and (step := row.get("command", row.get("op"))) is not None:
                argument = row["argument"]
                text = argument.value if isinstance(argument, ast.Constant) else written(argument)
                if text is not None or isinstance(argument, ast.Call):
                    found += [f"line {node.lineno}: {bad}" for bad in bare_argument(written(step), HOLE if text is None else text)]
    return found


def bare_in_text(source: str) -> list[str]:
    """The same in a C# driver or a page: a typed row in a string or a comment, and a row handed over with its argument."""
    return [f"line {i}: {bad}" for i, line in enumerate(source.splitlines(), 1) for bad in bare_in(line) + CALLED.findall(line)]


def typed_sources() -> dict[str, list[Path]]:
    """Every file that types rows into the shell or Look Lab, or shows a person how: script files, drivers and pages."""
    built = {"bin", "obj", ".godot"}

    def under(folder: Path, pattern: str) -> list[Path]:
        return sorted(path for path in folder.rglob(pattern) if not built & set(path.relative_to(folder).parts))
    data = LOOKLAB / "data"
    return {
        "json": [path for path in under(SHELL, "*.json") if SHELL / "project" not in path.parents]
                + sorted((data / "samples" / "jumble").glob("*.json")) + sorted(data.glob("design/*.json")) + sorted(data.glob("learn/*.json")),
        "python": [path for path in under(SHELL, "*.py")] + under(ROOT / "tools" / "perf", "*.py") + under(LOOKLAB / "fixtures", "*.py"),
        "text": under(SHELL / "project", "*.cs") + under(LOOKLAB / "app", "*.cs") + under(SHELL, "*.md"),
    }


class TypedCapsTest(unittest.TestCase):
    """A script types what a person types: a cap is its cell, C1 to C600, in every typed row."""

    def test_no_script_or_driver_types_a_bare_number_for_a_cap(self):
        read = {"json": lambda text: bare_in_json(json.loads(text)), "python": bare_in_python, "text": bare_in_text}
        bad, typed = [], 0
        for kind, paths in typed_sources().items():
            self.assertTrue(paths, f"no {kind} files are read")
            for path in paths:
                text = path.read_text(encoding="utf-8-sig")
                typed += sum(text.count(row) for row in CAP_ROWS)
                bad += [f"{path.relative_to(ROOT).as_posix()}: {found}" for found in read[kind](text)]
        self.assertGreater(typed, 100, "the scan reads too few typed rows")
        self.assertEqual(bad, [], f"{len(bad)} typed rows name a cap by a bare number; a person types its cell (150 is C151):\n" + "\n".join(bad))

    def test_the_gate_moves_its_cap_as_a_person_types_it(self):
        sys.path.insert(0, str(SHELL))
        try:
            import gate_d02
        finally:
            sys.path.remove(str(SHELL))
        script = json.loads((SHELL / "d02_scripts" / "gate-g1.json").read_text(encoding="utf-8"))
        moved = gate_d02.at_cap(script, 91)
        self.assertEqual(bare_in_json(moved), [])
        self.assertIn({"text": "> jumble.cap.name C92"}, moved["steps"])
        self.assertIn({"command": "grip.select", "argument": "C92"}, moved["steps"])

    def test_the_scan_finds_a_bare_number_and_leaves_ids_to_the_host(self):
        for step in ({"text": "> jumble.cap.name 150"}, {"text": "jumble.cap.name 0"}, {"command": "jumble.cap.name", "argument": "150"},
                     {"op": "card.pin", "argument": "17"}, {"command": "grip.select", "argument": "150 3"}, {"command": "grip.select", "argument": 150},
                     {"command": "filter.preview", "argument": "not rim 150 or lattice"}, {"command": "filter.preview", "argument": "inside-a-cap 150"},
                     {"click_text": "cap 91"}, {"note": "typed: jumble.cap.name 91"}, {"repeat": {"steps": [{"text": "> card.pin 17"}]}}):
            self.assertTrue(bare_in_json({"steps": [step]}), step)
        for step in ({"text": "> jumble.cap.name C151"}, {"command": "grip.select", "argument": "C151 3"}, {"command": "grip.select"}, {"cap_click": 1},
                     {"command": "grip.select", "argument": '{"cap": 150, "frame": 3}'}, {"command": "jumble.cap.name", "arguments": {"cap": 150}},
                     {"command": "card.track", "argument": "4021"}, {"command": "filter.preview", "argument": "not rim C151 or height >= 2"}):
            self.assertEqual(bare_in_json({"steps": [step]}), [], step)
        opened = [{"text": "> jumble.cap.name"}, {"chord": "Enter"}]
        self.assertTrue(bare_in_json([*opened, {"text": "15"}]))
        self.assertEqual(bare_in_json([*opened, {"text": "C15"}, {"chord": "Enter"}, {"text": "15"}]), [])
        self.assertEqual(bare_in_json([*opened, {"chord": "Escape"}, {"text": "15"}]), [])
        for source in ('S = ["text > jumble.cap.name 150"]', 'S = ["text > jumble.cap.name", "chord Enter", "text 15"]', 's = f"> jumble.cap.name {cap}"',
                       's = {"command": "grip.select", "argument": "2"}', 's = {"command": "grip.select", "argument": str(cap)}'):
            self.assertTrue(bare_in_python(source), source)
        for source in ('S = ["text > jumble.cap.name C151"]', 's = f"> jumble.cap.name {cell_name(cap)}"', 's = {"command": "grip.select", "argument": cell_name(cap)}'):
            self.assertEqual(bare_in_python(source), [], source)
        self.assertTrue(bare_in_text('palette.Type("> jumble.cap.name 91");') and bare_in_text('Run("card.pin", "17");'))
        self.assertEqual(bare_in_text('palette.Type("> jumble.cap.name C92"); Run("card.pin", "C18");'), [])


if __name__ == "__main__":
    unittest.main()
