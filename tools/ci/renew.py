"""After a join of two branches: renew every derived file of the repository, and name what somebody has to decide.

    python tools/ci/renew.py             renew; one line for each file that changed, and for each thing left to decide
    python tools/ci/renew.py --check     change nothing; name what is out of date
    python tools/ci/renew.py --answers   also what needs cargo: what Rust tests keep in files (the host's answers, the
                                         language's reference pages)

Exit code 0 when everything is up to date, 1 when something is out of date (--check) or left to decide, and 2 when a step
failed or the join still has a conflict. A run on a clean checkout needs less than a minute.

Each step gives the content of the files that it makes, or what it cannot know, and this runner alone writes: a file in the
working copy, never in Git's index. A step gets what the steps before it made, so --check finds the same files as a run. The
steps that do not wait for each other run side by side, each in a process of its own.

Never renewed here, and named instead: a digest of a file in conflict or of one that the next commit would not hold; a
digest of the record of a run on a machine, of the model in assets/ or of the frozen format packet; a verdict; a sentence.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime
import importlib.util
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import traceback
from collections import Counter
from concurrent.futures import FIRST_COMPLETED, Future, ProcessPoolExecutor, ThreadPoolExecutor, wait
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]

PROGRESS = "docs/progress/1.0/"
LANGUAGE = "docs/language/"
WIKI = "docs/wiki/"
TABLE = PROGRESS + "command-table.json"
SCENARIOS = (PROGRESS + "stage3-scenarios.json", PROGRESS + "stage3-scenarios.md")
INVENTORY = "tools/release/language-inventory.json"
LANGUAGE_PAGES = tuple(LANGUAGE + name for name in ("errors.md", "supported-data.md", "policy.md"))
GLOSSARY = PROGRESS + "glossary/glossary.md"
SITTING = "tools/perf/d03/rows.json"
PACKET = "docs/architecture/1.0/language/format-packet/"
PINS = PACKET + "candidate.json"
STATE = "renderer/shell/solve-state.json"
STARTS = "renderer/shell/start-surfaces.json"
CHECKS = "tools/ci/run_headless.py"
KEYS = "rust/c600-command/src/keys/keymap.rs"
KEY_TEST = "rust/c600-command/tests/keymap.rs"
DESIGN = "tools/looklab/data/design/keymap.json"
# What a Rust test keeps in a file it writes when a variable of this form is set, and compares otherwise.
KEEPS = r'env::var(_os)?\("C600_(WRITE_[A-Z_]+|DOCS_BLESS)"'
# The file of this one is written after a review only, as its test says.
REVIEWED = {"C600_WRITE_EVIDENCE"}
KEPT = ("tools/looklab/tests/host_*.json", "renderer/bridge/host/tests/data/solve-readings.json",
        "renderer/bridge/host/tests/data/solve-tree.json")  # written whole
CARGO = ("cargo",)
# Files that a step makes whole from their sources: a conflict in one of them is settled by making it anew.
MADE = {TABLE, *SCENARIOS, INVENTORY, *LANGUAGE_PAGES, GLOSSARY, SITTING}
# A claim of these kinds cites what a run on a machine left behind. Such a record does not change; another one is another claim.
RECORDS = {"performance", "actual_windows_directx"}


@dataclass
class Found:
    """What a step found: the files as they should be, a word on each, and what it cannot know."""
    files: dict[str, bytes] = field(default_factory=dict)
    words: dict[str, str] = field(default_factory=dict)
    decide: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)  # worth a look; no check is red because of it


@dataclass
class Index:
    """What Git knows of the working copy's files."""
    tracked: set[str]
    unsettled: set[str]
    changed: set[str]  # with content that is not in the index

    def why_not(self, path: str) -> str:
        """Why a commit made now would not hold `path` as it stands here; empty where it would."""
        if path not in self.tracked:
            return "it is neither in the commit nor in the index: git add it first"
        if path in self.unsettled or path in self.changed:
            return "it stands here otherwise than in the index: git add it first"
        return ""


@dataclass(frozen=True)
class Step:
    name: str
    make: Callable[[Path, dict[str, bytes], Index], Found]
    after: tuple[str, ...] = ()
    ask: tuple[str, ...] = ()  # the repository's own check of the same thing, asked at the end


def load(path: Path):
    """A script of the repository as a module. What it imports from its own folder is found too."""
    sys.path.insert(0, str(path.parent))
    name = "renew_" + path.stem
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def line_of(text: str, piece: str, start: int = 0) -> int:
    """The number of the line in which `piece` begins, from the place `start` on."""
    return text.count("\n", 0, text.index(piece, start)) + 1


# ----- what is made whole from its sources -----

def table(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    builder = load(root / PROGRESS / "build_command_table.py")
    with tempfile.TemporaryDirectory() as folder:
        out = Path(folder) / "table.json"
        builder.main(["--out", str(out)])
        made = out.read_bytes()
    return Found({TABLE: made}, {TABLE: f"{len(json.loads(made)['commands'])} commands"})


def scenarios(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    builder = load(root / "tools/stage3/build_scenarios.py")
    source = pending.get(TABLE) or (root / TABLE).read_bytes()
    try:
        catalogue = builder.build(table=json.loads(source))
    except builder.BuildError as error:
        return Found(decide=[f"{builder.RULES}: {line}" for line in str(error).splitlines()])
    catalogue["command_table"]["sha256"] = builder.hashlib.sha256(source).hexdigest()
    texts = zip(SCENARIOS, (builder.dump(catalogue), builder.page(catalogue)))
    return Found({path: text.encode() for path, text in texts},
                 notes=[f"{builder.RULES}: these words are gone; read the rules that name them again: {source}"
                        for source in builder.moved()])


def inventory(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    package = load(root / "tools/release/language_package.py")
    made = package.derive_inventory(root)
    named = sorted({entry["path"] for part in ("compiled_files", "runtime_files") for entry in made[part]} - index.tracked)
    return Found({INVENTORY: package.canonical(made)}, decide=[f"{path}: the product's inventory names it, and {index.why_not(path)}" for path in named])


def language(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    docs = load(root / "tools/language/docs.py")
    with tempfile.TemporaryDirectory() as folder:
        if INVENTORY in pending:
            docs.INVENTORY = Path(folder) / "inventory.json"
            docs.INVENTORY.write_bytes(pending[INVENTORY])
        pages = docs.generated()
    found = Found({path.relative_to(root).as_posix(): text.encode() for path, text in pages.items()})
    # The one example of language.md is the whole source of the words module.
    overview = (root / LANGUAGE / "language.md").read_bytes().decode()
    head, mark, rest = overview.partition("```text\n")
    if mark:
        source = (root / "rust/c600-library/src/words.6cs").read_bytes().decode()
        found.files[LANGUAGE + "language.md"] = (head + mark + source + rest[rest.index("```"):]).encode()
    # What is wrong in a page that somebody writes. The generated pages are right above.
    found.decide = [problem for problem in docs.check({}) if not problem.startswith(tuple(found.files)) or "language.md" in problem]
    return found


def glossary(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    build = load(root / PROGRESS / "glossary/build.py")
    terms, path = build.load(), build.load(build.PATH)
    path["first_use"] = build.first_use(terms)
    found = Found({build.PATH.relative_to(root).as_posix(): (json.dumps(path, indent=1, ensure_ascii=False) + "\n").encode(),
                   GLOSSARY: build.page(terms, path).encode()})
    found.decide = [f"{PROGRESS}glossary/terms.json: {error}" for error in build.term_errors(terms) + build.manifest_errors(terms)]
    return found


def sitting(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    return Found({SITTING: load(root / "tools/perf/d03/make_rows.py").expected().encode()})


# ----- digests -----

def old_lines(root: Path, path: str, sha: str, digest: Callable[[bytes], str]) -> list[str] | None:
    """The lines of the version of `path` that has the digest `sha`, from the whole history."""
    raw = subprocess.run(["git", "log", "--full-history", "-m", "--raw", "--no-abbrev", "--no-renames", "--format=", "--", path],
                         cwd=root, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    blobs = dict.fromkeys(blob for line in raw.splitlines() if line.startswith(":") for blob in reversed(line.split()[2:4]))
    for blob in blobs:
        if set(blob) != {"0"}:
            data = subprocess.run(["git", "cat-file", "blob", blob], cwd=root, check=True, capture_output=True).stdout
            if digest(data) == sha:
                return data.decode("utf-8").splitlines()
    return None


def new_line(old: list[str] | None, number: int, text: str) -> tuple[int | None, str]:
    """Where line `number` of `old` stands in `text`, and its words. None unless the words stand there as often as before."""
    if old is None or not 0 < number <= len(old):
        return None, ""
    words = old[number - 1].strip()
    before = [n for n, line in enumerate(old, 1) if line.strip() == words]
    after = [n for n, line in enumerate(text.splitlines(), 1) if line.strip() == words]
    return after[before.index(number)] if words and len(before) == len(after) else None, words


def digests(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    """The digests and line numbers in the claims of the wiki, and the pins of the format packet. Each of them may name a file
    that another one is in, so they are gone through until nothing changes."""
    lint, packet = load(ROOT / "tools/wiki/lint.py"), load(ROOT / PACKET / "check_vectors.py")
    made: dict[str, bytes] = {}
    decide: dict[tuple[str, str], str] = {}
    words: dict[str, dict[str, None]] = {}
    spare = tempfile.TemporaryDirectory()

    def content(path: str) -> bytes:
        return next((files[path] for files in (made, pending) if path in files), None) or (root / path).read_bytes()

    def digest(data: bytes) -> str:
        place = Path(spare.name) / "one"
        place.write_bytes(data)
        return lint.file_sha256(place)

    def why_not(path: str) -> str:
        if not (root / path).is_file():
            return "it is gone: say where it is now"
        if path not in made and path not in pending and index.why_not(path):
            return index.why_not(path)
        if path.startswith("assets/"):
            return "the model is another one: that needs a new identity and the owner's word"
        return ""

    def claim_line(page: str, number: int, raw: str) -> str:
        claim = lint.parse_front_matter(f"---\nclaims:\n{raw.strip()}\n---\n")[0]["claims"][0]
        name, path, sha = claim.get("id"), claim.get("path"), claim.get("sha256")
        if not (path and sha) or not (root / path).is_file():
            return raw  # the linter names a file that is gone
        now = digest(content(path))
        if now == sha:
            return raw
        why = why_not(path)
        if not why and claim.get("evidence_kind") in RECORDS:
            why = f"it is the record of a run and it changed: read whether the claim still holds, then write sha256: {now}"
        at, said = claim.get("line"), ""
        if not why and at:
            at, said = new_line(old_lines(root, path, sha, digest), at, content(path).decode("utf-8"))
            if at is None:
                why = (f"the words of line {claim['line']} ({said[:90]!r}) are not there as before" if said else
                       f"no commit holds the version that the claim read, so line {claim['line']} cannot be followed")
                why += f": find the line that says it now, then write line: and sha256: {now}"
        if why:
            decide[page, name] = f"{WIKI}{page}:{number}: claim {name} cites {path}; {why}"
            return raw
        decide.pop((page, name), None)
        moved = f", line {claim['line']} is {at}" if at and at != claim["line"] else ""
        words.setdefault(WIKI + page, {})[f"claim {name} ({Path(path).name}{moved})"] = None
        for key, value in (("sha256", now), ("line", at), ("checked_at", datetime.date.today())):
            raw = re.sub(rf"\b{key}: [\w-]+", f"{key}: {value}", raw, count=1) if value else raw
        return raw

    def claims(page: str) -> None:
        text = content(WIKI + page).decode("utf-8")
        try:
            meta, body = lint.parse_front_matter(text.replace("\r\n", "\n"))
        except ValueError:
            return  # the linter says so
        if meta.get("status") == "stale":
            return
        lines, key = text.splitlines(keepends=True), ""
        for at, raw in enumerate(lines[1:], 1):
            if raw.strip() == "---":
                break
            key = raw.split(":")[0] if raw[:1].isalpha() else key
            if key == "claims" and lint.FLOW_MAP.match(raw):
                lines[at] = claim_line(page, at + 1, raw)
        if "".join(lines) != text:
            made[WIKI + page] = "".join(lines).encode()

    def pins() -> None:
        text = content(PINS).decode("utf-8")
        inventory = json.loads(text)
        for part in ("candidate", "inputs"):
            for entry in inventory[part]:
                path, sha = entry["path"], entry["sha256"]
                now = packet.sha(content(path)) if (root / path).is_file() else ""
                if now == sha:
                    continue
                why = why_not(path) or ("" if part == "inputs" else "it is a part of the frozen packet: a change of it is a new "
                                                                    "packet and needs the owner's word")
                found = re.compile(rf'("path": {re.escape(json.dumps(path))},\s*"sha256": "){sha}"').search(text)
                if why or not found:
                    why = why or "the pin is not written as the others are"
                    decide[PINS, path] = f"{PINS}:{line_of(text, json.dumps(path), text.index(json.dumps(part)))}: the pin of {path}; {why}"
                    continue
                decide.pop((PINS, path), None)
                text = text[:found.start()] + found[1] + now + '"' + text[found.end():]
                words.setdefault(PINS, {})[f"the pin of {path}"] = None
        if text.encode() != content(PINS):
            made[PINS] = text.encode()

    with spare:
        pages = sorted(path.relative_to(root / WIKI).as_posix() for path in (root / WIKI).rglob("*.md"))
        for _ in range(9):
            before = dict(made)
            for page in pages:
                if page not in lint.SPECIAL:
                    claims(page)
            pins()
            if made == before:
                break
        else:
            raise RuntimeError("the digests name each other in a circle and never settle")
    for error in lint.lint(root / WIKI, root):
        page = error.partition(":")[0]
        if "digest changed for" in error:
            continue
        if error.endswith("not listed in index.md"):
            meta = lint.parse_front_matter((root / WIKI / page).read_text(encoding="utf-8"))[0]
            error = f"index.md: write in its list: - [{meta['id']}]({page}) — {meta['summary']} `{meta['status']}`"
        decide["lint", error] = WIKI + error
    return Found(made, {path: ", ".join(said) for path, said in words.items()}, list(decide.values()))


# ----- lists of verdicts -----

def strict(pairs: list[tuple[str, object]]) -> dict:
    """Two entries of one name, as a join may leave them: JSON would silently keep the last."""
    names = [name for name, _ in pairs]
    if twice := sorted({name for name in names if names.count(name) > 1}):
        raise ValueError(f"two entries have the name {', '.join(twice)}: make one of them")
    return dict(pairs)


def state(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    """The members of the window's classes that can keep something of a solve, with a verdict on each."""
    reader = load(root / "tests/solve_state.py")
    text = (root / STATE).read_bytes().decode()
    ledger = json.loads(text, object_pairs_hook=strict)
    verdicts = [key for key, value in ledger.items() if isinstance(value, dict)]
    there = {(owner, name) for owner, names in reader.members().items() for name in names}
    found, named, out = Found(), {}, []

    def place(verdict: str, key: str) -> int:
        return line_of(text, f"  {json.dumps(key, ensure_ascii=False)}: ", text.index(f' "{verdict}": {{'))

    for verdict in verdicts:
        for key, entry in list(ledger[verdict].items()):
            owner, names = entry.split(": ") if verdict == "cleared" else (key, entry)
            for name in names.split():
                if (owner, name) in named:
                    found.decide.append(f"{STATE}:{place(verdict, key)}: {owner}.{name} has a second verdict; the first is in line {named[owner, name]}: keep one")
                named[owner, name] = place(verdict, key)
            left = [name for name in names.split() if (owner, name) in there]
            if left != names.split():
                out += [f"{owner}.{name} ({verdict})" for name in names.split() if name not in left]
                ledger[verdict][key] = (f"{owner}: " if verdict == "cleared" else "") + " ".join(left)
                if not left:
                    del ledger[verdict][key]
    if out:
        found.files[STATE] = (json.dumps(ledger, indent=1, ensure_ascii=False) + "\n").encode()
        found.words[STATE] = "took out what is gone: " + ", ".join(out)
    new: dict[str, list[str]] = {}
    for owner, name in sorted(there - set(named)):
        new.setdefault(owner, []).append(name)
    sources = [(path, path.read_text(encoding="utf-8")) for path in reader.sources()] if new else []
    for owner, names in new.items():
        head = re.compile(rf"\b(?:class|record) (?:class )?{owner.split('.')[-1]}\b")
        where = next((f"{path.relative_to(root).as_posix()}:{source.count(chr(10), 0, member.start()) + 1}" for path, source in sources
                      if head.search(code := reader.blank(source) if head.search(source) else "")
                      and (member := re.compile(rf"\b{names[0]}\b").search(code, head.search(code).start()))), "")
        have = [f"{verdict} in line {place(verdict, owner)}" for verdict in verdicts if verdict != "cleared" and owner in ledger[verdict]]
        found.decide.append(f'{STATE}: {json.dumps(owner)}: {json.dumps(" ".join(names))} has no verdict ({where})'
                            + (f"; {owner} stands under {', '.join(have)}" if have else ""))
    if new:
        found.decide.append(f"{STATE}: write each under {', '.join(verdicts[1:])}, or under cleared with the calls that clear it at a switch "
                            "(the head of tests/solve_state.py says what each means)")
    for wrong in reader.Reader().wrong(ledger):
        entry = wrong.partition(": ")[0]
        found.decide.append(f"{STATE}:{place('cleared', entry) if entry in ledger['cleared'] else 1}: the code does not do it: {wrong}")
    return found


def starts(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    """Every place that asks which start of the window this is. Each has a verdict and a sentence, so nothing is taken out here."""
    reader = load(root / "tests/test_k2_start.py")
    text = (root / STARTS).read_bytes().decode()
    uses = json.loads(text, object_pairs_hook=strict)["uses"]
    new, gone = reader.unknown(reader.uses(), uses)
    found = Found()
    for path, line in new:
        code = reader.code(root / path)
        at = next((n for n, one in enumerate(code, 1) if one.strip() and line.startswith(one.strip() + " ")), 1)
        same = next((entry for entry in uses.get(path, []) if entry["at"] in line), None)
        found.decide.append(f"{path}:{at}: no verdict on `{code[at - 1].strip()[:110]}`; write in {STARTS}"
                            + (f':{line_of(text, json.dumps(same["at"], ensure_ascii=False), text.index(json.dumps(path)))} "times": '
                               f"{same.get('times', 1) + 1}, if its sentence holds for this place too" if same else
                               f' under {json.dumps(path)}: {{"at": "a piece of that line", "verdict": "{" | ".join(sorted(reader.VERDICTS))}", "what": "..."}}'))
    for path, piece in gone:
        line = line_of(text, json.dumps(piece, ensure_ascii=False), text.index(json.dumps(path)))
        found.decide.append(f"{STARTS}:{line}: `{piece}` stands in {path} less often than the entry says: take it out, or correct `at` or `times`")
    return found


def lists(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    """CI's list of checks: each Python test is in it, or in the list of those that no CI run plays."""
    text = (root / CHECKS).read_bytes().decode()
    checks = load(root / CHECKS)
    listed = {check[0] for check in checks.CHECKS}
    there = {f"tests/{path.name}" for path in (root / "tests").glob("test_*.py")}
    found = Found()
    last = line_of(text, "\n]\n", re.search(r"^CHECKS\b", text, re.M).start()) + 1

    def place(path: str, start: int = 0) -> int:
        return line_of(text, path if path in text[start:] else path[len("tests/test_"):-len(".py")], start)

    for path in sorted(there - listed - set(checks.NOT_RUN)):
        found.decide.append(f'{CHECKS}:{last}: write ["{path}"], in CHECKS above this line, with its seconds in SECONDS when they are more than '
                            f"{getattr(checks, 'DEFAULT_SECONDS', 5)}; or write it in NOT_RUN, if no CI run can play it")
    for path in sorted((listed | set(checks.NOT_RUN)) - there):
        if not (root / path).is_file():
            found.decide.append(f"{CHECKS}:{place(path)}: {path} is gone: take it out, or write its new name")
    for path in sorted(listed & set(checks.NOT_RUN)):
        found.decide.append(f"{CHECKS}:{place(path, re.search(r'^NOT_RUN', text, re.M).start())}: {path} is in CHECKS too: take it out of NOT_RUN")
    return found


def bindings(text: str) -> list[tuple[str, str, str]]:
    """Chord, routing class and row of each binding with one chord in `default_specs`, read from its source. What is written in
    another way than these is a failure, so that no key is lost unseen."""
    start = text.index("pub fn default_specs()")
    body = re.sub(r"//[^\n]*", "", text[start:text.index("\n}\n", start)])
    head = re.compile(r"BindingSpec::new\(\s*&\[([^\]]*)\],\s*(\w+),\s*\"([\w.]+)\"")
    classes = {"Global": "global", "Text": "text", "ListClass": "list"}
    loops = [(loop.start(), loop[1]) for loop in re.finditer(r"\bfor [^{]*? in (\[[^\]]*\]|TWIST_KEYS)\s*(?:\.iter\(\)\s*\.enumerate\(\)\s*)?\{", body)]
    found, spelled = [], list(head.finditer(body))
    if len(spelled) != body.count("BindingSpec::new("):
        raise ValueError(f"{KEYS}: a binding of default_specs is written in a way that this reader does not know")
    for one in spelled:
        keys = [key.strip() for key in one[1].split(",") if key.strip()]
        over, around = ([source for at, source in reversed(loops) if at < one.start()] + ["", ""])[:2]
        if all(key.startswith('"') for key in keys):
            chords = [keys[0].strip('"')] if len(keys) == 1 else []
        elif keys == ["*key"] and over.startswith("["):
            chords = re.findall(r'"([^"]+)"', over)
        elif keys == ["chord.as_str()"] and around == "TWIST_KEYS" and over == '[(key.to_owned(), forward), (format!("Shift+{key}"), inverse)]':
            twist = re.findall(r'\("(\w+)", \d+, \d+\)', text[text.index("pub const TWIST_KEYS"):start])
            chords = [chord for key in twist for chord in (key, "Shift+" + key)]
        else:
            raise ValueError(f"{KEYS}: the chord {one[1]} of {one[3]} is written in a way that this reader does not know")
        found += [(physical(chord), classes[one[2]], one[3]) for chord in chords]
    return found


def physical(chord: str) -> str:
    """The chord with its modifiers in order; a letter in quotes is the key that types it on US QWERTY."""
    *held, key = chord.split("+")
    if letter := re.fullmatch(r"'([a-zA-Z])'", key):
        held, key = [*held, *(["Shift"] if letter[1].isupper() else [])], "Key" + letter[1].upper()
    elif not re.fullmatch(r"\w+", key):
        raise ValueError(f"{KEYS}: this reader does not know the key {key}")
    return "+".join([*sorted(set(held)), key])


def keys(root: Path, pending: dict[str, bytes], index: Index) -> Found:
    """The design's keys that do something else here, or nothing: what the_default_map_follows_the_design_row_by_row in
    c600-command says after a build. Whether a key may differ is somebody's word, so the lists are not written here."""
    rows = bindings((root / KEYS).read_bytes().decode())
    now: dict[str, list[str]] = {"HELD": [], "ABSENT": []}
    agreed = 0
    for row in json.loads((root / DESIGN).read_bytes())["bindings"]:
        *held, last = row["key"].split("+")
        last = ("Arrow" + last if last in ("Left", "Right") else last if len(last) > 1 else ("Digit" if last.isdigit() else "Key") + last)
        chord = physical("+".join([*held, last]))
        bound = [sorted({command for at, kind, command in rows if (at, kind) == (chord, one)}) for one in ("text", "global")]
        mine = (bound[0] if row["context"] == "editor" else []) or bound[1]
        name = f"{row['context']} {row['key']}: {row['command']}"
        if row["command"] in mine:
            agreed += 1
        elif mine:
            now["HELD"].append(f"{name} / {', '.join(mine)}")
        else:
            now["ABSENT"].append(name)
    text, found = (root / KEY_TEST).read_bytes().decode(), Found()
    for name, rows_now in now.items():
        start = text.index(f"const {name}: [&str; ")
        listed = re.findall(r'"([^"\n]+)"', text[start:text.index("];", start)])
        size = f"and make it `const {name}: [&str; {len(rows_now)}]`"
        for row in listed:
            if row not in rows_now:
                found.decide.append(f'{KEY_TEST}:{line_of(text, json.dumps(row), start)}: "{row}" is no longer so; if that is meant, take the line out {size}')
        for at, row in enumerate(rows_now):
            if row not in listed:
                before = next((one for one in reversed(rows_now[:at]) if one in listed), None)
                line = line_of(text, json.dumps(before), start) if before else line_of(text, f"const {name}")
                found.decide.append(f'{KEY_TEST}:{line}: the key map and the design differ now; if that is meant, write after this line "{row}", {size}')
        if sorted(listed) == sorted(rows_now) and listed != rows_now:
            found.decide.append(f"{KEY_TEST}:{line_of(text, f'const {name}')}: {name} is in another order than the design's rows")
    said = re.search(r"agreed, (\d+),", text)
    if said and int(said[1]) != agreed:
        found.decide.append(f"{KEY_TEST}:{line_of(text, said[0])}: {agreed} rows agree with the design, not {said[1]}; if that is meant, write {agreed} and name the keys")
    return found


STEPS = (
    Step("command table", table),
    Step("scenarios", scenarios, ("command table",), ("tools/stage3/build_scenarios.py", "--check")),
    Step("inventory", inventory, (), ("tools/release/language_package.py", "check")),
    Step("language pages", language, ("inventory",), ("tools/language/docs.py", "--check")),
    Step("glossary", glossary, (), (PROGRESS + "glossary/build.py", "--check")),
    Step("sitting", sitting, (), ("tools/perf/d03/make_rows.py", "--check")),
    Step("solve state", state),
    Step("starts", starts),
    Step("CI list", lists),
    Step("key map", keys),
)
# Last, since a claim or a pin may name a file that another step makes. The other three make none.
DIGESTS = Step("digests", digests, tuple(step.name for step in STEPS if step.make not in (starts, lists, keys)), ("tools/wiki/lint.py",))


# ----- the run -----

def git(root: Path, *args: str) -> list[str]:
    out = subprocess.run(["git", *args], cwd=root, check=True, capture_output=True).stdout
    return [name for name in out.decode("utf-8", "surrogateescape").split("\0") if name]


def index_of(root: Path) -> Index:
    return Index(set(git(root, "ls-files", "-z")), {line.split("\t", 1)[1] for line in git(root, "ls-files", "-u", "-z")},
                 set(git(root, "diff", "--name-only", "-z")))


def grep(root: Path, pattern: str, *where: str) -> list[tuple[str, int, str]]:
    out = subprocess.run(["git", "-c", "core.quotepath=off", "grep", "-nIE", pattern, "--", *where], cwd=root, capture_output=True)
    if out.returncode > 1:
        raise RuntimeError(out.stderr.decode("utf-8", "replace").strip())
    rows = (line.split(":", 2) for line in out.stdout.decode("utf-8", "replace").splitlines())
    return [(path, int(number), text) for path, number, text in rows]


def conflicts(root: Path, index: Index, made: set[str]) -> list[str]:
    """What is left of a join in files that no step makes whole."""
    marks: dict[str, str] = {}
    for path, number, _ in grep(root, "^(<{7}|>{7})( |$)"):
        marks.setdefault(path, f"{path}:{number}: a conflict of the join stands here: settle it first (of two digests either one will do)")
    for path in index.unsettled:
        marks.setdefault(path, f"{path}: Git still lists it as in conflict: git add it, once it is settled")
    return [words for path, words in sorted(marks.items()) if path not in made]


def make(step: Step, root: Path, pending: dict[str, bytes], index: Index) -> Found | str:
    """Runs in a process of its own. What a step prints is kept, and told only when it fails."""
    said = io.StringIO()
    try:
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
            found = step.make(root, pending, index)
        # Only what differs from the disk.
        found.files = {path: data for path, data in found.files.items()
                       if not (root / path).is_file() or (root / path).read_bytes() != data}
        return found
    except BaseException as error:  # noqa: BLE001 - a script that leaves with SystemExit has failed too
        at = traceback.extract_tb(error.__traceback__)[-1]
        words = [str(error) if not isinstance(error, SystemExit) else "", *said.getvalue().strip().splitlines()[-3:]]
        return f"{type(error).__name__}: {' '.join(filter(None, words))} ({Path(at.filename).name}:{at.lineno})"


def environment() -> dict[str, str]:
    return dict(os.environ, PYTHONUTF8="1", PYTHONDONTWRITEBYTECODE="1")


def ask(root: Path, step: Step) -> str:
    """The repository's own check of what `step` makes: empty when it passes, else what it says."""
    done = subprocess.run([sys.executable, *step.ask], cwd=root, env=environment(), capture_output=True, text=True, encoding="utf-8", errors="replace")
    return "" if done.returncode == 0 else "; ".join((done.stdout + done.stderr).strip().splitlines()[-4:]) or f"exit {done.returncode}"


def tests_at(text: str, number: int) -> list[str]:
    """The test that line `number` of a Rust file stands in, or the tests that call the function it stands in."""
    heads = list(re.finditer(r"^( *)(?:pub(?:\(\w+\))? )?fn (\w+)", text, re.M))
    inside = [head for head in heads if text.count("\n", 0, head.start()) < number]
    if not inside:
        return []
    tests = {head.start(): head[2] for head in heads if re.search(r"#\[test\]\s*(?:#\[[^\n]*\]\s*|//[^\n]*\n\s*)*$", text[:head.start()])}
    if inside[-1].start() in tests:
        return [inside[-1][2]]
    ends = [head.start() for head in heads[1:]] + [len(text)]
    return [head[2] for head, end in zip(heads, ends) if head.start() in tests and re.search(rf"\b{inside[-1][2]}\(", text[head.end():end])]


def keepers(root: Path) -> dict[tuple[str, tuple[str, ...]], list[str]]:
    """The Rust tests that keep something in a file, found by the variable in their code: for each variable and each call of
    cargo (workspace, package, targets) the names of the tests."""
    targets: dict[tuple[str, str, str, bool], set[str]] = {}
    tests: dict[tuple[str, str, str, bool], list[str]] = {}
    for path, number, line in grep(root, KEEPS, "rust/*.rs", "renderer/bridge/*.rs"):
        file = root / path
        crate = next(folder for folder in file.parents if (folder / "Cargo.toml").is_file())
        package = re.search(r'^name = "(.+)"', (crate / "Cargo.toml").read_text(encoding="utf-8"), re.M)
        names = tests_at(file.read_text(encoding="utf-8"), number)
        where = file.relative_to(crate).parts
        if where[0] == "src":
            programs = [""]
        elif len(where) == 2:
            programs = [file.stem]
        else:  # a module that one or more of the test programs hold
            programs = [one.stem for one in sorted((crate / "tests").glob("*.rs")) if re.search(rf"^mod {where[1]};", one.read_text(encoding="utf-8"), re.M)]
        if not package or not names or not programs:
            raise ValueError(f"{path}:{number}: no test is known that plays this line")
        at = (re.search(KEEPS, line)[0].split('"')[1], "rust" if path.startswith("rust/") else "renderer/bridge", package[1], where[0] == "src")
        targets.setdefault(at, set()).update(programs)
        tests.setdefault(at, []).extend(names)
    return {(at[0], ("--manifest-path", at[1] + "/Cargo.toml", "-p", at[2],
                     *(("--lib",) if at[3] else (word for one in sorted(targets[at]) for word in ("--test", one))))): tests[at] for at in sorted(tests)}


def unsaved(root: Path) -> dict[str, bytes | None]:
    """Each file that differs from the index or is new, with what it holds."""
    names = {*git(root, "diff", "--name-only", "-z"), *git(root, "ls-files", "-o", "--exclude-standard", "-z")}
    return {name: (root / name).read_bytes() if (root / name).is_file() else None for name in names}


def cargo(root: Path, check: bool) -> list[tuple[str, str]]:
    """Runs the tests that keep something: to write it, and then to compare it once, as GitHub will. Gives what there is to say."""
    told: list[tuple[str, str]] = []
    before = unsaved(root)
    for (variable, arguments), tests in keepers(root).items():
        command = [*CARGO, "test", "--locked", "--offline", "--no-fail-fast", *arguments, "--", *sorted(set(tests))]
        by_hand = f"{variable}=1 cargo {' '.join(command[len(CARGO):])}"
        for write in (False,) if check or variable in REVIEWED else (True, False):
            env = {key: value for key, value in environment().items() if key != variable} | ({variable: "1"} if write else {})
            done = subprocess.run(command, cwd=root, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
            ends = Counter(re.findall(r"^test (?:.*::)?(\w+)(?: - [^\n]*?)? \.\.\. (ok|FAILED)", done.stdout, re.M))
            red = sorted({name for name in tests if ends[name, "FAILED"]})
            # Several programs may have a test of one name. A name that cargo did not find is no error to cargo.
            unseen = sorted({name for name in tests if ends[name, "ok"] + ends[name, "FAILED"] < tests.count(name)})
            if unseen or (done.returncode and not red):
                said = [line.strip() for line in done.stderr.splitlines() if re.match(r"error", line)]
                told.append(("failed", f"{', '.join(unseen or tests)} did not run to its end: {by_hand}: {'; '.join(said[:4]) or f'exit {done.returncode}'}"))
            elif red and variable in REVIEWED:
                told.append(("to decide", f"{', '.join(red)}: the file it keeps is no longer so; if that was reviewed and is meant, write it: {by_hand}"))
            elif red and check:
                told.append(("out of date", f"what {', '.join(red)} keeps: {by_hand}"))
            elif red:
                told.append(("failed", f"{', '.join(red)}: red {'while it wrote' if write else 'right after it was written'}: {by_hand}"))
            if unseen or red or done.returncode:
                break
    after = unsaved(root)
    changed = sorted(path for path in before.keys() | after.keys() if before.get(path, 0) != after.get(path, 0))
    return [*(("renewed", path) for path in changed), *told]


def run(root: Path, check: bool = False, answers: bool = False, steps: tuple[Step, ...] = (*STEPS, DIGESTS)) -> int:
    began = time.monotonic()
    index = index_of(root)
    count = {"failed": 0, "to decide": 0, "renewed": 0, "out of date": 0}

    def say(what: str, words: str) -> None:
        count[what] = count.get(what, 0) + 1
        print(f"{what:<12}{words}", flush=True)

    kept = {path.relative_to(root).as_posix() for pattern in KEPT for path in root.glob(pattern)} if answers else set()
    if left := conflicts(root, index, MADE | kept):
        for words in left:
            say("failed", words)
        print("nothing was renewed: the join is not settled")
        return 2

    pending: dict[str, bytes] = {}
    changed: dict[str, list[str]] = {}  # by step: the files that it makes otherwise than they stand
    bad: dict[str, bool] = {}  # by step: did it fail
    told: set[str] = set()  # the steps that said themselves what is left
    waiting = list(steps)
    asked: dict[Future, Step] = {}

    def fail(step: Step, words: str) -> None:
        bad[step.name] = True
        say("failed", f"{step.name}: {words}")

    def take(step: Step, found: Found | str) -> None:
        if isinstance(found, str):
            return fail(step, found)
        bad[step.name] = False
        for path, data in found.files.items():
            pending[path] = data
            changed.setdefault(step.name, []).append(path)
            if not check:
                try:
                    (root / path).write_bytes(data)
                except OSError as error:
                    return fail(step, f"{path} could not be written: {error}")
            words = found.words.get(path, "")
            say("out of date" if check else "renewed", path + (f": {words}" if words else "") + ("; now git add it" if path in index.unsettled else ""))
        for words in found.decide:
            told.add(step.name)
            say("to decide", words)
        for words in found.notes:
            say("look", words)

    with ProcessPoolExecutor(min(len(steps), max(2, (os.cpu_count() or 4) - 1))) as pool:
        while waiting or asked:
            for step in list(waiting):
                if missing := [name for name in step.after if bad.get(name)]:
                    waiting.remove(step)
                    fail(step, f"not done, because {' and '.join(missing)} failed")
                elif not {one.name for one in (*waiting, *asked.values())} & set(step.after):
                    waiting.remove(step)
                    # What needs cargo is made when the table stands on the disk, and before a digest is taken.
                    if step is steps[-1] and answers:
                        for what, words in cargo(root, check):
                            if what == "renewed":
                                if (root / words).is_file():
                                    pending[words] = (root / words).read_bytes()
                                words += ": what the program answers now; read the difference"
                            say(what, words)
                    asked[pool.submit(make, step, root, dict(pending), index)] = step
            if not asked:
                continue
            for done in wait(asked, return_when=FIRST_COMPLETED).done:
                step = asked.pop(done)
                take(step, done.result() if done.exception() is None else f"its process ended: {done.exception()}")
        # The end: what was written is made once more and has to be the same, and the repository's own checks are asked.
        again = [] if check else [step for step in steps if step.name in changed and not bad[step.name]]
        seconds = {step.name: pool.submit(make, step, root, {}, index_of(root)) for step in again}
        with ThreadPoolExecutor(4) as threads:
            checks = {step: threads.submit(ask, root, step) for step in steps
                      if step.ask and not bad[step.name] and step.name not in told and not (check and step.name in changed)}
        for step in again:
            found = seconds[step.name].result()
            if isinstance(found, str) or found.files:
                fail(step, f"made once more, it is not the same: {found if isinstance(found, str) else ', '.join(found.files)}")
        for step, answer in checks.items():
            if answer.result():
                fail(step, f"its own check is red: python {' '.join(step.ask)}: {answer.result()}")

    took = f"{time.monotonic() - began:.0f} s"
    if not any(count[what] for what in ("failed", "to decide", "out of date")):
        print(f"up to date after {took}; {count['renewed']} file(s) renewed" + ("" if answers else "; what needs cargo was not looked at (--answers)"))
        return 0
    print(f"not done after {took}: " + ", ".join(f"{number} {what}" for what, number in count.items() if number))
    return 2 if count["failed"] else 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="change nothing; exit 1 with the names of what is out of date")
    parser.add_argument("--answers", action="store_true", help="also what needs cargo: the host's kept answers and the language's reference pages")
    args = parser.parse_args(argv)
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    return run(ROOT, args.check, args.answers)


if __name__ == "__main__":
    sys.exit(main())
