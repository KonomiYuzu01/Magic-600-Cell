"""D0's Python-generated pages and the checks of the hand-written ones (LP6 milestone 2; PHS.34, EV5.2, EV5.10).

  python tools/language/docs.py --check   verify the generated pages and the hand-written pages; write nothing
  python tools/language/docs.py --write   regenerate the generated pages, then check

Generated here, under docs/language/:
  errors.md   chapter 13's error catalogue: every registry row with its form, status, category, retry, rule source,
              and the product crates whose source raises the code. The registry is parsed where it stands by
              tests/test_error_registry.py and the raised codes come from tests/test_language_scans.py's literal scan,
              so neither parser is duplicated. Chapter 13 is frozen and is only read.
  supported-data.md   model identities, language identifiers and record editions, from the product inventory
                      (LP6 K0), the model manifest and the format packet's FP.4 table.
  policy.md           policy table version 2 and its base tier (OV-5), with the policy identity.

`rust/c600-docs/tests/d0_docs.rs` generates the reference and principle-record pages; this tool does not touch them.

The checks of every Markdown page under docs/language/ (generated or not):
  - every relative link resolves to a file, and every `#anchor` into the glossary resolves to one of its anchors;
  - every chapter 13 code a page names in backticks is a registry row;
  - every test a page cites as `path::function` is a function that file defines;
  - no page holds a private path, a user name in a path or a Windows user folder.

Exit 0 when everything is current and clean, 1 with the problems otherwise. Source evidence only: nothing here is
Windows, DirectX, input, long-session or performance evidence.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests"))
import test_error_registry as reg  # noqa: E402
import test_language_scans as scans  # noqa: E402

DOCS = ROOT / "docs/language"
ERRORS = DOCS / "errors.md"
GLOSSARY = ROOT / "docs/progress/1.0/glossary/glossary.md"
REGISTRY_LINK = "../architecture/1.0/language/architecture/13-errors.md"
SUPPORTED = DOCS / "supported-data.md"
INVENTORY = ROOT / "tools/release/language-inventory.json"
MODEL_MANIFEST = ROOT / "assets/manifest.json"
FORMAT_PACKET = ROOT / "docs/architecture/1.0/language/format-packet/README.md"
FORMAT_PACKET_LINK = "../architecture/1.0/language/format-packet/README.md"
IR_SOURCE = ROOT / "rust/c600-ir/src/lib.rs"
POLICY = DOCS / "policy.md"
POLICY_TABLE = ROOT / "rust/c600-check/policy/table-v3.json"
BASE_TIER = ROOT / "rust/c600-check/policy/base-tier-v2.json"
FACTS_TEXT = {
    "none": "none",
    "state-independent": "state-independent",
    "state-dependent": "state-dependent: beside a preview only in an own tool on Full",
}
IDENTITY_FIELDS_SOURCE = ROOT / "rust/c600-module/src/form.rs"
EDITION = re.compile(r'^edition "([^"]+)";', re.MULTILINE)

LINK = re.compile(r"(?<!!)\[[^\]]*\]\(([^)\s]+)\)")
HEADING_ANCHOR = re.compile(r'<a id="([^"]+)"></a>|^#+\s+(.*)$', re.MULTILINE)
SOURCE_TITLE = re.compile(r"^### ([A-Z]{2,3}[0-9]?): (.+)$", re.MULTILINE)
# A cited test: `path::function`, with a repository path to a Python or Rust file.
TEST_REF = re.compile(r"`((?:tests|rust|tools)/[\w./-]+\.(?:py|rs))::(\w+)`")
CODE_IN_BACKTICKS = re.compile(r"`(" + scans.CODE_IN_TEXT.pattern + r")`")
PRIVATE = (
    (re.compile(r"/home/[a-z_][\w.-]*/"), "a home folder"),
    (re.compile(r"/Users/[\w.-]+/"), "a user folder"),
    (re.compile(r"[A-Za-z]:\\\\?Users\\\\?", re.IGNORECASE), "a Windows user folder"),
    (re.compile(r"/tmp/claude"), "a session scratch path"),
    (re.compile(r"work/loop-memory"), "the private ledger folder"),
)


def cell(text: str) -> str:
    return text.replace("|", "\\|").replace("\n", " ").strip()


def raised_by(registry: reg.Registry) -> dict[str, list[str]]:
    """Each registry code with the product crates whose source raises it as a literal (src/ and build scripts)."""
    found: dict[str, set[str]] = {}
    for e in scans.emitted_codes(scans.lexed_sources(), registry):
        crate = e.path.split("/")[1]
        found.setdefault(e.code, set()).add(crate)
    return {code: sorted(crates) for code, crates in found.items()}


def retry_text(row: reg.Row, registry: reg.Registry) -> str:
    if row.retry:
        return f"`{row.retry}`"
    category = registry.categories.get(row.category)
    return f"`{category.retry}` (category default)" if category else "(category default)"


def render_errors(registry: reg.Registry, raised: dict[str, list[str]], titles: dict[str, str],
                  meanings: dict[str, str], forms: dict[str, str]) -> str:
    active = [r for r in registry.rows if r.status == "active"]
    out = [
        "# Error catalogue",
        "",
        "Generated by `tools/language/docs.py` from [chapter 13, the error registry](" + REGISTRY_LINK + ") (D0); edit "
        "the registry's sources, not this page. Chapter 13 is frozen: this page reads it and changes nothing.",
        "",
        "Every error a 600 Cell Script component returns carries one of these codes: `SOURCE:category.slug` (ERR.2). "
        "The category fixes whether a corrected or renewed request can succeed and the default retry. A retry value "
        "never authorizes an automatic retry (ERR.14). No error supplies a solving suggestion (ERR.15).",
        "",
        f"The registry holds {len(registry.rows)} rows: {len(active)} active, the rest reserved, retired or "
        "withdrawn before first use. *Raised in* names the product crates whose source (`src/` and build scripts, "
        "not tests) holds the code as a literal; a code with no crate there is not raised by product source in this "
        "build, which a reserved or a not-yet-used row expects.",
        "",
        "## Forms",
        "",
        "| Form | Contract |",
        "| --- | --- |",
        *[f"| `{name}` | {cell(text)} |" for name, text in forms.items()],
        "",
        "## Categories",
        "",
        "| Category | Meaning | Recoverable | Default retry | Required message data |",
        "| --- | --- | --- | --- | --- |",
    ]
    for name, c in registry.categories.items():
        out.append(f"| `{name}` | {cell(meanings.get(name, ''))} | "
                   f"{'yes' if c.recoverable else 'no'} | `{c.retry}` | {cell(c.message_data)} |")
    for source in registry.sources:
        rows = [r for r in registry.rows if r.source == source]
        out += ["", f"## {source}: {titles.get(source, source)}", ""]
        if not rows:
            out.append("No registry row.")
            continue
        out += ["| Code | Form | Status | Meaning | Retry | Rule source | Raised in |",
                "| --- | --- | --- | --- | --- | --- | --- |"]
        for r in rows:
            crates = ", ".join(f"`{c}`" for c in raised.get(r.code, [])) or "none"
            out.append(f"| `{r.code}` | {cell(r.form)} | {r.status} | {cell(r.meaning)} | {retry_text(r, registry)} | "
                       f"{cell(r.rule_source)} | {crates} |")
    return "\n".join(out) + "\n"


def category_meanings(text: str) -> dict[str, str]:
    """The Meaning cell of each row of section 3's category table, which the registry parser does not keep."""
    lines = text.split("\n")
    start, end = reg.sections(lines)["3"]
    return {reg.unquote(row[0]): row[1] for _, row in reg.table(lines, start, end, "| Category | Meaning |")}


def form_contracts(text: str) -> dict[str, str]:
    """Each row of section 2's form table (ERR.9)."""
    lines = text.split("\n")
    start, end = reg.sections(lines)["2"]
    return {reg.unquote(row[0]): row[1] for _, row in reg.table(lines, start, end, "| Form | Contract |")}


def rust_const(path: Path, name: str) -> str:
    m = re.search(rf'pub const {name}: &str = "([^"]+)";', path.read_text(encoding="utf-8"))
    if m is None:
        raise SystemExit(f"{path.relative_to(ROOT).as_posix()}: no `{name}`")
    return m.group(1)


def identity_fields() -> list[str]:
    m = re.search(r"const IDENTITY_FIELDS: \[&str; \d+\] = \[([^\]]*)\];",
                  IDENTITY_FIELDS_SOURCE.read_text(encoding="utf-8"))
    if m is None:
        raise SystemExit("c600-module's form.rs holds no IDENTITY_FIELDS")
    return re.findall(r'"([^"]+)"', m.group(1))


def format_rows() -> dict[str, tuple[str, str, str]]:
    """FP.4's record table: each exact format with its record name, payload contract and freeze state."""
    lines = FORMAT_PACKET.read_text(encoding="utf-8").split("\n")
    out = {}
    start = next(i for i, line in enumerate(lines) if line.startswith("| Record | Exact `format` |"))
    for line in lines[start + 2:]:
        if not line.startswith("|"):
            break
        c = reg.cells(line)
        for name in re.findall(r"`([^`]+)`", c[1]):
            out[name] = (c[0], c[2], c[3])
    return out


def shipped_editions() -> list[str]:
    found = set()
    for path in (ROOT / "rust").glob("c600-*/src/**/*.6cs"):
        m = EDITION.search(path.read_text(encoding="utf-8"))
        if m:
            found.add(m.group(1))
    return sorted(found)


def render_supported(inventory: dict, manifest: dict) -> str:
    rows = format_rows()
    out = [
        "# Supported data",
        "",
        "Generated by `tools/language/docs.py` from the product inventory (`tools/release/language-inventory.json`), "
        "the model manifest (`assets/manifest.json`), the IR crate's version constants and the "
        f"[format packet]({FORMAT_PACKET_LINK})'s FP.4 table (D0); edit those sources, not this page.",
        "",
        "## Model identities",
        "",
        "Every module, record and session names the model it belongs to (KN0.1, FP.11). An identity block has the "
        "fields " + ", ".join(f"`{f}`" for f in identity_fields()) + ". 600-cell-Full's three jumbling-only fields are "
        "null. A jumbled puzzle's identity has `puzzle` `jumbling`, the same retained model's `model_id`, and names "
        "its menu, the menu's order and the contract revision, so each menu is a separate identity (the jumbling "
        "checker's [principle record](principles/jumble_checker.md) shows one).",
        "",
        "| Model | Manifest format | `model_id` | Geometry scope |",
        "| --- | --- | --- | --- |",
        f"| {manifest['puzzle']} | `{manifest['format']}` | `{manifest['model_id']}` | {cell(manifest['geometry_scope'])} |",
        "",
        "## Language",
        "",
        "| What | Value |",
        "| --- | --- |",
        "| Source edition of the shipped modules | " + ", ".join(f"`{e}`" for e in shipped_editions()) + " |",
        f"| IR version | `{rust_const(IR_SOURCE, 'IR_VERSION')}` |",
        f"| Executor contract | `{rust_const(IR_SOURCE, 'EXEC_CONTRACT')}` |",
        "",
        "## Record and file editions",
        "",
        "The record formats the product reads and writes, each at its version. *Contract* and *In the freeze* come "
        "from FP.4; a format FP.4 does not list says so.",
        "",
        "| Format | Version | Access | Record | Contract | In the freeze |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for e in inventory["editions"]:
        record, contract, frozen = rows.get(e["format"], ("not in FP.4", "", ""))
        out.append(f"| `{e['format']}` | {e['version']} | {', '.join(e['access'])} | {cell(record)} | {cell(contract)} | "
                   f"{cell(frozen)} |")
    out += [
        "",
        "## 0.4 sessions",
        "",
        "A 0.4 session migrates one way into 1.0 (path B): the importer reads a locked copy of the 0.4 database and "
        "never modifies the original session folder. What each part of a 0.4 session becomes is in "
        "[migration outcomes](migration.md).",
    ]
    return "\n".join(out) + "\n"


def render_policy(table_bytes: bytes, tier_bytes: bytes) -> str:
    table = json.loads(table_bytes)
    tier = json.loads(tier_bytes)
    identity = hashlib.sha256(table_bytes).hexdigest()
    tier_digest = hashlib.sha256(tier_bytes).hexdigest()
    if table["transparent"]["sha256"] != tier_digest:
        raise SystemExit("the policy table names another base tier than base-tier-v2.json")
    entries = tier["entries"]
    ins = sum(e["ruling"] == "in" for e in entries)
    out = [
        "# Boundary policy: table version 3",
        "",
        "Generated by `tools/language/docs.py` from `rust/c600-check/policy/table-v3.json` and "
        "`base-tier-v2.json` (D0); edit those files, not this page. The table is chapter 07's boundary policy as "
        "overlay OV-5 decides it (LQ2, owner, 26 November 2026) and extended by the owner's rulings of 26, 27 "
        "and 31 December 2026; its SHA-256 is the policy identity that admissions and summaries name.",
        "",
        "Status: **OV-5 version 3.** On 600-cell-Full one command of the solver's own tool (`own`) may read the state and "
        "prepare a preview, and the preview says that it read the state (owner, 31 December 2026). Every other class, a "
        "command that uses a module which is neither its own nor shipped, and the jumbled puzzle keep the two apart. The base tier is version 2's, and its reasons were written before.",
        "",
        "Version 2 (`table-v2.json`) stays readable for the records that name it. It added the seven jumbled-solve "
        "observation rows (`heights`, `height_counts`, `nu`, `rim_summary`, `covers`, `straddlers`, `units`) for a solver's "
        "own script (`own`, `forked_built_in`) in non-previewing runs alongside `choices`; `repair_list` stays out, and "
        "`imported`, `unknown` and `built_in` do not widen.",
        "",
        "| Item | Value |",
        "| --- | --- |",
        f"| Policy identity | `{identity}` |",
        f"| Table version | {table['policy_table']} |",
        f"| Form | `{table['form']}`; flow rule `{table['flow_rule']}`; stop rule `{table['stop_rule']}` |",
        "| Admitted classes | " + ", ".join(f"`{c}`" for c in table["admitted"]) + " |",
        "| Declassifiers | " + ", ".join(f"`{d}`" for d in table["declassifiers"]) + " |",
        "| Read in portions | " + ", ".join(f"`{row}`" for row in table["in_portions"]) + ", for observation only: such a "
        "command prepares no preview and returns or writes no word |",
        f"| Base tier | `base-tier-v2.json`, `{tier_digest}`: {len(entries)} entries, {ins} in, "
        f"{len(entries) - ins} out |",
        "",
        "## What each author class may do in a solving session",
        "",
        "| Class | Reads | Preview | Display | Both in one command |",
        "| --- | --- | --- | --- | --- |",
    ]
    for c in table["capabilities"]:
        out.append(f"| `{c['class']}` ({c['profile']}) | `{c['reads']}` | `{c['preview']}` | `{c['display']}` | "
                   f"`{c['reads_and_prepares']}` |")
    out += [
        "",
        "A solver's own tool (`own`, or `forked_built_in`) may call only the base tier's `in` entries in the solving "
        "profile. An entry with state-dependent facts is readable in a run that prepares no preview, and beside a "
        "preview only in the solver's own tool (`own`) on 600-cell-Full, the seven observation rows never (BND.39). An "
        "entry ruled `out` searches, minimises, ranks or selects over twists, words or caps, and is not callable "
        "there (BND.64).",
        "",
        "## The base tier",
        "",
        "| Entry | Kind | Ruling | Facts | Source | Reason |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for e in entries:
        name = f"{e['module']}.{e['entry']}" if e["kind"] == "function" else e["row"]
        ruling = e["ruling"]
        if "classes" in e:
            ruling += " (" + ", ".join(f"`{c}`" for c in e["classes"]) + ")"
        out.append(f"| `{name}` | {e['kind']} | {ruling} | {FACTS_TEXT.get(e['facts'], e['facts'])} | "
                   f"`{e['source']}` | {cell(e['reason'])} |")
    return "\n".join(out) + "\n"


def generated() -> dict[Path, str]:
    text = reg.REGISTRY_PATH.read_text(encoding="utf-8")
    registry = reg.parse_registry(text)
    titles = {m.group(1): m.group(2) for m in SOURCE_TITLE.finditer(text)}
    pages = {ERRORS: render_errors(registry, raised_by(registry), titles, category_meanings(text),
                                    form_contracts(text))}
    inventory = json.loads(INVENTORY.read_text(encoding="utf-8"))
    manifest = json.loads(MODEL_MANIFEST.read_text(encoding="utf-8"))
    pages[SUPPORTED] = render_supported(inventory, manifest)
    pages[POLICY] = render_policy(POLICY_TABLE.read_bytes(), BASE_TIER.read_bytes())
    return pages


def slug(heading: str) -> str:
    """GitHub's anchor for a heading: lower case, punctuation dropped, spaces to hyphens."""
    text = re.sub(r"[^\w\- ]", "", heading.strip().lower())
    return text.replace(" ", "-")


def anchors(path: Path) -> set[str]:
    found = set()
    for m in HEADING_ANCHOR.finditer(path.read_text(encoding="utf-8")):
        found.add(m.group(1) if m.group(1) else slug(m.group(2)))
    return found


def page_problems(path: Path, text: str, registry: reg.Registry, glossary_anchors: set[str]) -> list[str]:
    rel = path.relative_to(ROOT).as_posix()
    problems = []
    for m in LINK.finditer(text):
        target = m.group(1)
        if re.match(r"^[a-z]+:", target):
            continue
        file_part, _, anchor = target.partition("#")
        resolved = (path.parent / file_part).resolve() if file_part else path
        if not resolved.exists():
            problems.append(f"{rel}: the link `{target}` resolves to no file")
        elif anchor and resolved == GLOSSARY.resolve() and anchor not in glossary_anchors:
            problems.append(f"{rel}: the glossary has no anchor `{anchor}`")
    codes = {r.code for r in registry.rows}
    for m in CODE_IN_BACKTICKS.finditer(text):
        code = m.group(1)
        if (m.group(2) in registry.sources or m.group(3) in registry.categories) and code not in codes:
            problems.append(f"{rel}: `{code}` is no chapter 13 registry row")
    for m in TEST_REF.finditer(text):
        path, function = ROOT / m.group(1), m.group(2)
        if not path.is_file():
            problems.append(f"{rel}: the cited test file `{m.group(1)}` does not exist")
        elif not re.search(rf"\b(?:def|fn) {function}\(", path.read_text(encoding="utf-8")):
            problems.append(f"{rel}: `{m.group(1)}` defines no `{function}`")
    for pattern, what in PRIVATE:
        if pattern.search(text):
            problems.append(f"{rel}: holds {what}")
    return problems


def check(expected: dict[Path, str]) -> list[str]:
    problems = []
    for path, text in expected.items():
        if not path.exists():
            problems.append(f"{path.relative_to(ROOT).as_posix()}: missing; run tools/language/docs.py --write")
        elif path.read_text(encoding="utf-8") != text:
            problems.append(f"{path.relative_to(ROOT).as_posix()}: not current; run tools/language/docs.py --write")
    registry = reg.load_registry()
    glossary_anchors = anchors(GLOSSARY)
    for path in sorted(DOCS.rglob("*.md")):
        problems += page_problems(path, path.read_text(encoding="utf-8"), registry, glossary_anchors)
    return problems


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    args = ap.parse_args(argv)
    expected = generated()
    if args.write:
        for path, text in expected.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8", newline="\n")
    problems = check(expected)
    for p in problems:
        print(p)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
