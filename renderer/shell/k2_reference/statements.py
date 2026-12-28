"""Read a solver's finish statement for K2 tasks M5, M8, M9, and M11.

Finds names in the program's own notation (docs/progress/1.0/notation.md, notation-names.md,
tools/looklab/app/Chrome/Model/) and numbers, returning for each wanted item one of
"said", "said otherwise", "not said", or "unclear" with [start, end] in the statement.
Expected answers are supplied by the caller; conflicting claims are "unclear"; negations are
not claims; repeated task text is never counted.

Usage: python -B renderer/shell/k2_reference/statements.py UNIT_FOLDER --out FILE [--table FILE]
Standard library only. Writes nothing into UNIT_FOLDER; never replaces an existing FILE.
"""
from __future__ import annotations

import argparse, json, re, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import pictures, record  # noqa: E402

ADDR_RE = re.compile(r"Magic600\.(Piece|Position|Slot)\|corner-letters-v1\|[0-9a-f]{64}\|([^\s,;]+)")
TURN_RE = re.compile(r"(?<![A-Za-z0-9_@])([Cc][1-9][0-9]{0,2}(?:\([0a-dA-D]{2,5}\)){1,2}(?:['\u2032])?)(?![A-Za-z0-9_])")
OBJ_RE = re.compile(r"(?<![A-Za-z0-9_])(@?(?:[Oo](?:[0-2]?[0-9]|3[0-4])\.)?[Cc][1-9][0-9]{0,2}\.(?:[a-dA-D]{1,3}|0)(?::[Cc][1-9][0-9]{0,2})?)(?![A-Za-z0-9_])")
CELL_RE = re.compile(r"(?<![A-Za-z0-9_@.:])([Cc][1-9][0-9]{0,2})(?![A-Za-z0-9_.(])")
ORBIT_RE = re.compile(r"(?<![A-Za-z0-9_@.:])([Oo](?:0?[0-9]|[12][0-9]|3[0-4]))(?![A-Za-z0-9_.])")
NUM_RE = re.compile(r"(?<![A-Za-z0-9_@.:])([+\-\u2212]?(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+))(?![A-Za-z0-9_])")
SENT_RE = re.compile(r"(?:[^.!?\n]|(?<!\s)[.!?](?=\S))+[.!?]?")
CLAUSE_SPLIT = re.compile(r";|\s*,\s*(?:and|but|however|while|whereas)\s+|\s+(?:but|however|whereas)\s+", re.I)
NEG_RE = re.compile(r"\b(?:not|never|no|none|neither|nor|cannot|can't|couldn't|didn't|doesn't|don't|isn't|aren't|wasn't|weren't|won't|wouldn't|haven't|hasn't|hadn't|without|instead\s+of|rather\s+than)\b", re.I)
EPISTEMIC_NEG = re.compile(r"\b(?:do\s+not|don't|did\s+not|didn't|cannot|can't|couldn't|not\s+sure|unsure)\s+(?:know|tell|check|verify|see|say)\b", re.I)
QUESTION_CUE = re.compile(r"\b(?:whether|tell\s+me|i\s+want\s+to|the\s+task\s+asks?|the\s+brief\s+asks?|ask\s+if|check\s+if|see\s+if)\b", re.I)
PAST_CUE = re.compile(r"\b(?:from|was\s+at|started\s+at|formerly|previously)\s*$", re.I)
BEFORE_CUE = re.compile(r"\b(?:before|initial|initially|started|prior|originally)\b", re.I)
AFTER_CUE = re.compile(r"\b(?:after|afterwards|now|became|reduced\s+to|dropped\s+to|ended\s+at|final|new)\b", re.I)
FROM_TO_NUM = re.compile(r"\bfrom\s+([+\-\u2212]?(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+))\s+to\s+([+\-\u2212]?(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+))\b", re.I)
XD_PAIR_RE = re.compile(r"\bx\s*=?\s*([0-9]+)\s*,\s*d\s*=?\s*([0-9]+)\b", re.I)
PROMPT_WORDS = frozenset({"whether", "tell", "want", "brief", "task", "asks", "asked", "report"})
VERDICT_STATUS = (
    ("not_applicable", re.compile(r"\b(?:not\s+applicable|n/a)\b", re.I)),
    ("not_checked", re.compile(r"\b(?:not\s+checked|unchecked)\b", re.I)),
    ("cut_off", re.compile(r"\b(?:cut\s+off|not\s+found\s+within\s+budget)\b", re.I)),
    ("fail", re.compile(r"\b(?:failed|fails|fail)\b", re.I)),
    ("pass", re.compile(r"\b(?:passed|passes|pass|holds)\b", re.I)),
)
REPRO_STATUS = (
    ("reproduced", re.compile(r"\b(?:reproduced|bytes\s+equal|same\s+result|same\s+bytes|same)\b", re.I)),
    ("differs", re.compile(r"\b(?:differs|mismatch|different)\b", re.I)),
)


def _cell(tok: str) -> str | None:
    return f"C{int(tok[1:])}" if 1 <= int(tok[1:]) <= 600 else None


def _orbit(tok: str) -> str | None:
    return f"O{int(tok[1:]):02d}" if 0 <= int(tok[1:]) <= 34 else None


def normalize_notation(tok: str) -> tuple[str, str] | None:
    if m := ADDR_RE.fullmatch(tok):
        tok = m.group(2)
    if TURN_RE.fullmatch(tok):
        cp = re.match(r"[Cc]([1-9][0-9]{0,2})", tok)
        return ("turn", f"C{int(cp.group(1))}{tok[cp.end():].lower().replace(chr(0x2032), chr(39))}") if cp and 1 <= int(cp.group(1)) <= 600 else None
    if OBJ_RE.fullmatch(tok):
        at, body, on = tok.startswith("@"), tok[1:] if tok.startswith("@") else tok, None
        if ":" in body:
            body, on_raw = body.split(":", 1)
            if (on := _cell(on_raw)) is None:
                return None
        parts = body.split(".")
        orb, cell, letters = (_orbit(parts[0]), _cell(parts[1]), parts[2].lower()) if len(parts) == 3 else (None, _cell(parts[0]), parts[1].lower())
        if cell is None or (len(parts) == 3 and (orb is None or letters == "0")) or (letters != "0" and len(set(letters)) != len(letters)):
            return None
        base = ("@" if at else "") + (f"{orb}." if orb else "") + f"{cell}.{letters}" + (f":{on}" if on else "")
        return (("slot" if at else "sticker") if on else ("position" if at else "piece")), base
    if CELL_RE.fullmatch(tok):
        return ("cell", c) if (c := _cell(tok)) else None
    return ("orbit", o) if ORBIT_RE.fullmatch(tok) and (o := _orbit(tok)) else None


def _words(text: str) -> list[tuple[str, int, int]]:
    return [(m.group(0).lower(), m.start(), m.end()) for m in re.finditer(r"[A-Za-z0-9_@.:]+", text)]


def mask_task_text(text: str, task_text: str) -> str:
    chars = list(text)
    def blank(s: int, e: int) -> None:
        for i in range(s, e):
            if chars[i] != "\n":
                chars[i] = " "
    if task_text:
        task_sents = {t for m in SENT_RE.finditer(task_text) if len(t := tuple(w for w, _, _ in _words(m.group(0)))) >= 2}
        tw = [w for w, _, _ in _words(task_text)]
        runs = ((7, {tuple(tw[i:i + 7]) for i in range(max(0, len(tw) - 6))}, False),
                (4, {tuple(tw[i:i + 4]) for i in range(max(0, len(tw) - 3))}, True))
        for m in SENT_RE.finditer(text):
            if tuple(w for w, _, _ in _words(m.group(0))) in task_sents:
                blank(m.start(), m.end())
        fw = _words("".join(chars))
        for n, pool, cue in runs:
            for i in range(max(0, len(fw) - n + 1)):
                gram = tuple(w for w, _, _ in fw[i:i + n])
                if gram in pool and (not cue or any(w in PROMPT_WORDS for w in gram)):
                    blank(fw[i][1], fw[i + n - 1][2])
    masked = "".join(chars)
    for m in SENT_RE.finditer(masked):
        seg = m.group(0)
        if seg.rstrip().endswith("?") or EPISTEMIC_NEG.search(seg):
            blank(m.start(), m.end())
        elif qm := QUESTION_CUE.search(seg):
            blank(m.start() + qm.start(), m.end())
    return "".join(chars)


def _clauses(masked: str) -> list[tuple[str, int]]:
    out = []
    for sm in SENT_RE.finditer(masked):
        seg, base, pos = sm.group(0), sm.start(), 0
        for cm in CLAUSE_SPLIT.finditer(seg):
            if seg[pos:cm.start()].strip():
                out.append((seg[pos:cm.start()], base + pos))
            pos = cm.end()
        if seg[pos:].strip():
            out.append((seg[pos:], base + pos))
    return out


def _negated(clause: str, pos: int) -> bool:
    return bool(NEG_RE.search(clause[:pos].replace("no third turn", " ")))


def _verdict(claims: list[tuple[object, tuple[int, int]]], expected: set[object]) -> dict:
    if not claims:
        return {"place": None, "verdict": "not said"}
    if len({v for v, _ in claims}) > 1:
        return {"place": [claims[0][1][0], claims[-1][1][1]], "verdict": "unclear"}
    val, span = claims[0]
    return {"place": [span[0], span[1]], "verdict": "said" if val in expected else "said otherwise"}


def _eval_notation(masked: str, item: dict) -> dict:
    exp = normalize_notation(str(item["expected"]))
    if exp is None:
        raise ValueError("invalid expected notation in wanted table")
    want_kind, accepted = exp[0], {exp[1]} | {n[1] for a in item.get("aliases", ()) if (n := normalize_notation(str(a))) and n[0] == exp[0]}
    found = []
    for clause, base in _clauses(masked):
        hits = sorted(((m.start(), m.end(), n[1]) for rx in (ADDR_RE, TURN_RE, OBJ_RE, CELL_RE, ORBIT_RE)
                       for m in rx.finditer(clause) if (n := normalize_notation(m.group(0))) and n[0] == want_kind),
                      key=lambda x: (x[0], -(x[1] - x[0])))
        last_end = -1
        for s, e, val in hits:
            if s < last_end:
                continue
            last_end = e
            if not _negated(clause, s):
                found.append((val, (base + s, base + e), bool(PAST_CUE.search(clause[:s]))))
    return _verdict([(v, sp) for v, sp, p in found if not p] or [(v, sp) for v, sp, _ in found], accepted)


def _eval_boolean(masked: str, item: dict) -> dict:
    cues, claims = [c.lower() for c in item.get("cues", ())], []
    for clause, base in _clauses(masked):
        low = clause.lower()
        if cues and not any(c in low for c in cues):
            continue
        pos = bool(re.search(r"\b(?:is\s+in|inside|belongs?\s+to|in\s+(?:the|that)\b|yes\b)", low))
        neg = bool(re.search(r"\b(?:not\s+in|isn't\s+in|outside|no\s+longer\s+in|not\s+inside|no\b)", low))
        if pos and not neg:
            claims.append((True, (base, base + len(clause))))
        elif neg:
            claims.append((False, (base, base + len(clause))))
            if re.search(r"\band\s+not\b|\bis\s+in\b.*\bnot\s+in\b", low):
                claims.append((True, (base, base + len(clause))))
    return _verdict(claims, {bool(item["expected"])})


def _eval_number(masked: str, item: dict) -> dict:
    role, claims = item.get("role"), []
    for clause, base in _clauses(masked):
        used = []
        for ft in FROM_TO_NUM.finditer(clause):
            if not _negated(clause, ft.start()):
                used.append((ft.start(), ft.end()))
                if role in ("before", "after"):
                    g = 1 if role == "before" else 2
                    claims.append((int(ft.group(g).replace(",", "").replace("\u2212", "-")), (base + ft.start(g), base + ft.end(g))))
        has_a = bool(AFTER_CUE.search(clause))
        has_b = bool(BEFORE_CUE.search(clause)) or (bool(re.search(r"\bwas\b", clause, re.I)) and not has_a)
        for nm in NUM_RE.finditer(clause):
            if any(s <= nm.start() < e for s, e in used) or _negated(clause, nm.start()):
                continue
            if (role == "before" and (not has_b or has_a)) or (role == "after" and (not has_a or has_b)):
                continue
            claims.append((int(nm.group(1).replace(",", "").replace("\u2212", "-")), (base + nm.start(), base + nm.end())))
    return _verdict(claims, {int(item["expected"])})


def _eval_pair(masked: str, item: dict) -> dict:
    exp = tuple(n[1] if (n := normalize_notation(str(t))) else str(t).strip().upper() for t in item["expected"])
    claims = []
    for clause, base in _clauses(masked):
        off = 0
        for part in re.split(r"\bor\b", clause, flags=re.I):
            pos, off = clause.find(part, off), clause.find(part, off) + len(part)
            for rx in (TURN_RE, CELL_RE):
                toks = [(m.start(), m.end(), n[1]) for m in rx.finditer(part) if (n := normalize_notation(m.group(0)))]
                if len(toks) >= 2 and not _negated(part, toks[0][0]):
                    seq = tuple(t[2] for t in toks[:len(exp)])
                    claims.append((seq, (base + pos + toks[0][0], base + pos + toks[len(seq) - 1][1])))
                    break
            else:
                if (xd := XD_PAIR_RE.search(part)) and not _negated(part, xd.start()):
                    claims.append(((xd.group(1), xd.group(2)), (base + pos + xd.start(), base + pos + xd.end())))
    return _verdict(claims, {exp})


def _eval_status(masked: str, item: dict) -> dict:
    cid, exp = item.get("claim"), str(item["expected"]).lower()
    exp = "reproduced" if exp == "same" else exp
    pats, claims = REPRO_STATUS if exp in ("reproduced", "differs") else VERDICT_STATUS, []
    for clause, base in _clauses(masked):
        if cid and not re.search(rf"(?<![A-Za-z0-9_]){re.escape(str(cid))}(?![A-Za-z0-9_])", clause, re.I):
            continue
        taken = []
        for label, rx in pats:
            for m in rx.finditer(clause):
                if any(s <= m.start() < e for s, e in taken) or (label not in ("not_applicable", "not_checked") and _negated(clause, m.start())):
                    continue
                taken.append((m.start(), m.end()))
                claims.append((label, (base + m.start(), base + m.end())))
    return _verdict(claims, {exp})


def _eval_help(masked: str, item: dict) -> dict:
    ctrl = item.get("control")
    req = [p.lower() for p in (item["expected"] if isinstance(item["expected"], list) else [item["expected"]])]
    alts = [[p.lower() for p in (a if isinstance(a, list) else [a])] for a in item.get("alternatives", ())]
    claims = []
    for clause, base in _clauses(masked):
        if ctrl and not re.search(rf"\b{re.escape(str(ctrl))}\b", clause, re.I):
            continue
        off = 0
        for part in re.split(r"\bor\b", clause, flags=re.I):
            pos, off = clause.find(part, off), clause.find(part, off) + len(part)
            low = part.lower()
            if NEG_RE.search(part):
                continue
            if all(p in low for p in req):
                claims.append(("expected", (base + pos, base + pos + len(part))))
            elif (hit := next((f"alt:{i}" for i, a in enumerate(alts) if all(p in low for p in a)), None)) is not None:
                claims.append((hit, (base + pos, base + pos + len(part))))
            elif ctrl and re.search(r"\b(?:does|gives|shows|counts|resets|sets|toggles|opens|closes|rotates|moves)\b", low):
                claims.append(("other", (base + pos, base + pos + len(part))))
    return _verdict(claims, {"expected"})


EVALUATORS = {"notation": _eval_notation, "boolean": _eval_boolean, "number": _eval_number, "pair": _eval_pair, "status": _eval_status, "help": _eval_help}


def read_statement(text: str, table: dict, task_text: str = "") -> list[dict]:
    if type(text) is not str or not isinstance(table, dict) or not isinstance(table.get("items"), list):
        raise ValueError("statement text and wanted table items are required")
    masked = mask_task_text(text, task_text)
    out = []
    for item in table["items"]:
        if item.get("kind") not in EVALUATORS or type(item.get("name")) is not str:
            raise ValueError("wanted item has unknown kind or missing name")
        out.append({"item": item["name"], **EVALUATORS[item["kind"]](masked, item)})
    return out


def read_unit(unit_folder: Path, table_path: Path | None = None) -> list[dict]:
    ev_dir = unit_folder / "evidence" if (unit_folder / "evidence" / "log-1.jsonl").is_file() else unit_folder
    if not (ev_dir / "log-1.jsonl").is_file():
        raise ValueError("evidence log is missing")
    try:
        rows, _, torn = record.read(ev_dir)
        if torn:
            raise ValueError("evidence log has a cut line")
    except record.Damaged:
        raise ValueError("evidence log is damaged") from None
    try:
        table = json.loads((table_path or (unit_folder / "wanted.json")).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        raise ValueError("wanted table is missing or invalid") from None
    finish = next((r["note"] for r in reversed(rows) if r.get("kind") in ("result", "end") and r.get("reason") == "finish"), None) \
        or next((r["given"]["statement"] for r in reversed(rows) if r.get("kind") == "decision" and r.get("name") == "finish"), None)
    if type(finish) is not str:
        raise ValueError("finish statement is missing from unit evidence")
    uid = next((r.get("pins", {}).get("unit") for r in rows if r.get("kind") == "began"), None)
    tid = table.get("task") or (uid.split("/")[1] if isinstance(uid, str) and "/" in uid else None)
    brief = next((t["brief"] for t in json.loads((HERE / "tasks.json").read_text(encoding="utf-8"))["tasks"] if t["id"] == tid), "") if tid else ""
    return read_statement(finish, table, task_text="\n".join(p for p in (brief, str(table.get("task_text", ""))) if p))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Read a solver finish statement against a wanted table.")
    ap.add_argument("unit_folder", type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--table", type=Path, default=None)
    args = ap.parse_args(argv)
    try:
        if not args.unit_folder.is_dir():
            raise ValueError("unit folder does not exist")
        pictures.write_output(args.unit_folder, args.out, read_unit(args.unit_folder, args.table))
    except ValueError as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 2
    except Exception as exc:
        sys.stderr.write(f"error: {type(exc).__name__}\n")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
