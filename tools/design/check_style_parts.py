"""The check of the parts of the window for the six styles (docs/progress/1.0/k2-style-parts.json).

It refuses a part without its six lines, an id, seat, state, move or shape that nobody knows, a floor plan that is
missing or does not fit, and a line of code that is not where the file says. Sizes are worked out from the least sizes
in the file: a pass says that a plan can fit, not how it looks in the window.

  python tools/design/check_style_parts.py              all faults; exit 1 if there is one
  python tools/design/check_style_parts.py --table      how each plan gives way, as a Markdown table
  python tools/design/check_style_parts.py --at COMMIT [--write]   where the code of the joined line stands now
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PARTS = ROOT / "docs/progress/1.0/k2-style-parts.json"
# The ids of K0 as the window's rebuild has them. K0 has no others until it takes the wanted ones.
K0_PARTS = set("global local further rail map gauges steps commit piece locks shelf stencil timeline notebook box claim examples "
               "dial repairs capmap finish day handover help keymap console settings".split())
K0_SEATS = set("views third corner over under aside lookup page band keys".split())
TBD, WAITS = "to be designed", "waits for the drawing"
KINDS = {"part", "wanted", "element", "layer", "icon", "scene"}
FIELDS = set("id name kind seat drawn_by today states text shown count least wants points forms moves lane kin styles".split())
ROOMS = [("Solve", False), ("Solve", True), ("Write", False), ("Research", False), ("Review", False)]
CORE = {"views", "third", "corner"}   # the core draws in these: two of them never overlap, and nothing is mounted on them
GAP = 2                               # pixels between two neighbours
MAIN = {"Solve": "views", "Write": "page", "Research": "page", "Review": "page"}
MAIN_SHARE = .4                       # the share of the window's width and height that a room's main seat keeps
GONE = {"drawer"}                     # a seat that has become a drawer takes no room until it is opened


# ---- trees
def children(node: dict) -> list[dict]:
    if "seat" in node:
        return []
    if "base" in node:
        return [node["base"]] + [x["node"] for x in node["on"]]
    return [x[1] for x in node.get("row", node.get("col"))]


def leaves(node: dict) -> list[dict]:
    return [node] if "seat" in node else [leaf for c in children(node) for leaf in leaves(c)]


def least(node: dict, shapes: dict, given: dict) -> tuple[int, int]:
    """The least size of a tree, with the shapes that some seats have given way to."""
    if "seat" in node:
        shape = given.get(node["seat"], node["shape"])
        return (0, 0) if shape in GONE else tuple(shapes[node["seat"]][shape])
    sizes = [least(c, shapes, given) for c in children(node)]
    if "base" in node:                # what stands on a mount, or in its hole, asks for no room of its own
        return sizes[0]
    seen = [s for s in sizes if s != (0, 0)]
    if not seen:
        return 0, 0
    gaps, w, h = GAP * (len(seen) - 1), [s[0] for s in seen], [s[1] for s in seen]
    return (sum(w) + gaps, max(h)) if "row" in node else (max(w), sum(h) + gaps)


def most(node: dict, seat: str, box: tuple[int, int], shapes: dict, given: dict) -> tuple[int, int] | None:
    """The room that a seat has when all others take their least."""
    if "seat" in node:
        return box if node["seat"] == seat else None
    kids = children(node)
    for i, c in enumerate(kids):
        if not any(leaf["seat"] == seat for leaf in leaves(c)):
            continue
        if "base" in node:
            return most(c, seat, box, shapes, given)
        rest = [s for j, k in enumerate(kids) if j != i and (s := least(k, shapes, given)) != (0, 0)]
        if "row" in node:
            return most(c, seat, (box[0] - sum(s[0] + GAP for s in rest), box[1]), shapes, given)
        return most(c, seat, (box[0], box[1] - sum(s[1] + GAP for s in rest)), shapes, given)
    return None


def fit(doc: dict, plan: dict, case: list, asked: dict = {}) -> tuple[str, list] | None:
    """How a plan fits a window: which tree, and the steps by which it gave way. None: not at all. asked: shapes that seats take."""
    box = (int(case[0] / case[2]), int(case[1] / case[2]))
    main = None if plan["jumble"] else MAIN[plan["room"]]
    for name, tree, gives in (("", plan["tree"], plan["gives"]), (plan["small"], doc["small"][plan["small"]]["tree"], doc["small"][plan["small"]]["gives"])):
        for n in range(len(gives) + 1):
            given = {**asked, **dict(gives[:n])}
            w, h = least(tree, doc["shapes"], given)
            if w > box[0] or h > box[1]:
                continue
            seen = most(tree, main, box, doc["shapes"], given) if main else None
            if seen and (seen[0] < MAIN_SHARE * box[0] or seen[1] < MAIN_SHARE * box[1]):
                continue
            return name, [f"{s}: {to}" for s, to in gives[:n]]
    return None


def tree_faults(doc: dict, name: str, tree: dict, gives: list, room: str | None) -> list[str]:
    out, shapes = [], doc["shapes"]
    parts = {p["id"]: p for p in doc["parts"]}
    held = leaves(tree)
    for leaf in held:
        seat = leaf["seat"]
        if leaf["shape"] not in shapes.get(seat, {}):
            out.append(f"{name}: seat {seat} has no shape {leaf['shape']}")
        for p in leaf["parts"]:
            if parts.get(p, {}).get("kind") not in ("part", "wanted"):
                out.append(f"{name}: {p} is no part that has a seat")
    seats = [leaf["seat"] for leaf in held]
    out += [f"{name}: seat {s} stands twice" for s in set(seats) if seats.count(s) > 1 and s != "views"]
    shown = [p for leaf in held for p in leaf["parts"]]
    out += [f"{name}: {p} stands twice" for p in set(shown) if shown.count(p) > 1]
    out += [f"{name}: no {p}" for p in ("bar", "tools", "band", "keys", "global", "local") if room and p not in shown]
    for seat, to in gives:
        if seat not in seats or not (to in GONE or to in shapes[seat]):
            out.append(f"{name}: {seat} cannot give way to {to}")
        if seat in ("views", "corner", "band", "keys"):
            out.append(f"{name}: {seat} never gives way")

    def walk(node: dict) -> None:
        for side in ("row", "col"):
            if side in node and not 97 <= sum(x[0] for x in node[side]) <= 103:
                out.append(f"{name}: the shares of a {side} make {sum(x[0] for x in node[side])}, not 100")
        if "base" in node:
            if any(leaf["seat"] in CORE for leaf in leaves(node["base"])):
                out.append(f"{name}: something is mounted on a view")
            for x in node["on"]:
                if not re.fullmatch(r"[a-z]+(\.[a-z0-9]+)+", x["at"]):
                    out.append(f"{name}: {x['at']} is no named point")
        for c in children(node):
            walk(c)
    walk(tree)
    return out


# ---- the file
def faults(doc: dict) -> list[str]:
    out: list[str] = []
    if doc.get("format") != "magic600-style-parts" or doc.get("version") != 1:
        return ["not a file of style parts, version 1"]
    styles, parts = [s["id"] for s in doc["styles"]], doc["parts"]
    if len(set(styles)) != 6:
        out.append("not six styles")
    ids, moves = [p["id"] for p in parts], [m["id"] for m in doc["moves"]]
    out += [f"{i} stands twice" for i in {i for i in ids if ids.count(i) > 1} | {m for m in moves if moves.count(m) > 1}]
    if set(doc["seats_k0"]) != K0_SEATS:
        out.append("the seats are not those of K0")
    seats = K0_SEATS | set(doc["seats_wanted"])
    named = {p["id"] for p in parts if p["kind"] == "part"}
    out += [f"K0's part {i} is missing" for i in sorted(K0_PARTS - named)] + [f"{i} is no part of K0" for i in sorted(named - K0_PARTS)]
    for p in parts:
        i = p["id"]
        if set(p) != FIELDS:
            out.append(f"{i}: fields {sorted(set(p) ^ FIELDS)}")
            continue
        if not re.fullmatch(r"[a-z]+(\.[a-z]+){0,2}", i):
            out.append(f"{i}: not an id")
        if p["kind"] not in KINDS:
            out.append(f"{i}: kind {p['kind']}")
        if p["seat"] is not None and p["seat"] not in seats:
            out.append(f"{i}: seat {p['seat']}")
        if p["kind"] == "part" and p["seat"] is None:
            out.append(f"{i}: a part needs a seat")
        if not p["states"] or p["states"][0] != "rest":
            out.append(f"{i}: the first state is rest")
        for field, known in (("states", doc["states"]), ("text", doc["text_roles"]), ("forms", doc["forms"]), ("moves", moves)):
            out += [f"{i}: {field} {v}" for v in p[field] if v not in known]
        if (p["least"] is None) != (p["wants"] is None) or p["least"] and any(a > b for a, b in zip(p["least"], p["wants"])):
            out.append(f"{i}: least and wants")
        if p["least"] is None and p["kind"] in ("part", "wanted"):
            out.append(f"{i}: a part needs a least size")
        if set(p["styles"]) != set(styles):
            out.append(f"{i}: not one line for each style")
        for s, line in p["styles"].items():
            if not line or len(line) > 220 or line != line.strip():
                out.append(f"{i}, {s}: the line")
            if (TBD in line and line != TBD) or (WAITS in line and not line.startswith(WAITS)):
                out.append(f"{i}, {s}: '{TBD}' stands alone and '{WAITS}' first")
        if p["kin"] is not None and (p["kin"] not in ids or p["kin"] == i):
            out.append(f"{i}: kin {p['kin']}")
        if p["kin"] is None and all(v == TBD or v.startswith(WAITS) for v in p["styles"].values()):
            out.append(f"{i}: no drawing shows it and no kin is named")
        if not p["drawn_by"] and p["today"] != "nothing yet":
            out.append(f"{i}: drawn today, but by what?")
    for m in doc["moves"]:
        if not 0 <= m["calm"] <= m["full"] or not m["reduced"] or m["of"] not in ("today", "new"):
            out.append(f"move {m['id']}: calm, full or reduced form")
    scenes = {p["id"] for p in parts if p["kind"] == "scene"}
    out += [f"event {e['id']}: play {e['play']}" for e in doc["events"] if e["play"] and e["play"] not in scenes]
    out += [f"material {m['id']}: style {m['style']}" for m in doc["materials"] if m["style"] not in styles + ["all"]]
    out += [f"material {m['id']}: no inputs" for m in doc["materials"] if not m["inputs"]]
    # the plans
    for name, small in doc["small"].items():
        out += tree_faults(doc, f"small plan {name}", small["tree"], small["gives"], None)
    have = [(p["style"], p["room"], p["jumble"]) for p in doc["plans"]]
    want = [(s, r, j) for s in styles for r, j in ROOMS]
    out += [f"no plan, or more than one: {k}" for k in want if have.count(k) != 1] + [f"a plan nobody asked for: {k}" for k in have if k not in want]
    for plan in doc["plans"]:
        name = f"{plan['style']}, {plan['room']}{' with Jumble' if plan['jumble'] else ''}"
        if plan["tree"] is None:
            if plan["state"] != WAITS:
                out.append(f"{name}: no tree")
            continue
        wrong = tree_faults(doc, name, plan["tree"], plan["gives"], plan["room"])
        out += wrong
        if not wrong:
            out += [f"{name}: does not fit {c[0]}x{c[1]} at text {c[2]}" for c in doc["cases"] if fit(doc, plan, c) is None]
            if plan["room"] == "Solve" and not plan["jumble"]:   # the third pane opens beside the pair, which then stands one over the other
                out += [f"{name}: no room for a third view at {c[0]}x{c[1]}" for c in doc["cases"] if c[2] == 1 and fit(doc, plan, c, {"views": "beside"}) is None]
    return out


# ---- the code that the file points at
def read(repo: Path, asked: set[tuple[str, str]]) -> dict[tuple[str, str], list[str] | None]:
    """The files at their commits, from one git process."""
    order = sorted(asked)
    run = subprocess.run(["git", "-C", str(repo), "cat-file", "--batch"], input="".join(f"{c}:{p}\n" for c, p in order).encode(), capture_output=True, check=True)
    out, data, at = {}, run.stdout, 0
    for key in order:
        end = data.index(b"\n", at)
        head, at = data[at:end].split(b" "), end + 1
        if head[-1] == b"missing":
            out[key] = None
            continue
        size = int(head[-1])
        out[key], at = data[at:at + size].decode("utf-8-sig", "replace").splitlines(), at + size + 1
    return out


def line_of(lines: list[str], symbol: str) -> int | None:
    if symbol.startswith('"'):
        rules = [re.escape(symbol)]
    else:
        rules = [rf"\b(class|record|struct|enum|interface)\s+{symbol}\b", rf"^\s*(public|private|internal|protected|static)\b.*\b{symbol}\s*(\(|=|\{{)"]
    return next((i for rule in rules for i, text in enumerate(lines, 1) if re.search(rule, text)), None)


def reference(doc: dict, ref: str) -> tuple[str, str, int, str]:
    m = re.fullmatch(r"(?:(\w+):)?([UMSD])/([\w./]+):(\d+) (.+)", ref)
    if not m:
        raise ValueError(f"not a reference: {ref}")
    return m[1] or "b", doc["roots"][m[2]] + "/" + m[3], int(m[4]), m[5]


def code(doc: dict, repo: Path, joined: str | None = None) -> tuple[list[str], list[str], dict[str, str]]:
    """Faults, notes, and where each moved reference stands. joined: read the joined line at this commit instead."""
    out, notes, moved = [], [], {}
    at = dict(doc["read_at"], **({"b": joined} if joined else {}))
    for branch, commit in list(at.items()):
        if subprocess.run(["git", "-C", str(repo), "cat-file", "-e", commit + "^{commit}"], capture_output=True).returncode:
            notes.append(f"{commit} ({branch}) is not in this clone: its lines were not checked")
            del at[branch]
    asked = {(at[b], path) for p in doc["parts"] for ref in p["drawn_by"] for b, path, _, _ in [reference(doc, ref)] if b in at}
    files = read(repo, asked)
    for p in doc["parts"]:
        for ref in p["drawn_by"]:
            branch, path, line, symbol = reference(doc, ref)
            if branch not in at:
                continue
            lines = files[at[branch], path]
            found = None if lines is None else line_of(lines, symbol)
            if found is None:
                out.append(f"{p['id']}: {symbol} is not in {path} at {at[branch][:9]}")
            elif found != line:
                moved[ref] = ref.replace(f":{line} ", f":{found} ", 1)
                if not joined:
                    out.append(f"{p['id']}: {symbol} stands at {path}:{found}, not {line}")
    return out, notes, moved


def table(doc: dict) -> str:
    rows = ["| Plan | " + " | ".join(f"{w}x{h}" + (f", text {t}" if t != 1 else "") for w, h, t in doc["cases"]) + " |", "| --- |" + " --- |" * len(doc["cases"])]
    for plan in doc["plans"]:
        if plan["tree"] is None:
            continue
        cells = []
        for case in doc["cases"]:
            got = fit(doc, plan, case)
            cells.append("does not fit" if got is None else ", ".join(([f"small plan `{got[0]}`"] if got[0] else []) + got[1]) or "whole")
        rows.append(f"| {plan['style']}, {plan['room']}{' + Jumble' if plan['jumble'] else ''} | " + " | ".join(cells) + " |")
    return "\n".join(rows)


def main() -> int:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--table", action="store_true")
    ask.add_argument("--at", metavar="COMMIT")
    ask.add_argument("--write", action="store_true", help="with --at: write the new lines and the commit into the file")
    args = ask.parse_args()
    text = PARTS.read_text(encoding="utf-8")
    doc = json.loads(text)
    if args.table:
        print(table(doc))
        return 0
    if args.at:
        commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--verify", args.at + "^{commit}"], capture_output=True, text=True).stdout.strip()
        if not commit:
            print(f"no commit {args.at}")
            return 1
        gone, notes, moved = code(doc, ROOT, commit)
        print("\n".join(gone + notes + [f"{a} -> {b}" for a, b in moved.items()]) or "every line stands where the file says")
        if args.write and not gone:
            for a, b in moved.items():
                text = text.replace(json.dumps(a), json.dumps(b))
            PARTS.write_text(text.replace(doc["read_at"]["b"], commit), encoding="utf-8", newline="\n")
        return 1 if gone else 0
    wrong, notes, _ = code(doc, ROOT)
    wrong = faults(doc) + wrong
    kinds = {k: sum(p["kind"] == k for p in doc["parts"]) for k in sorted(KINDS)}
    print("\n".join(wrong + notes + [f"{len(doc['parts'])} parts {kinds}, {len(doc['moves'])} moves, {len(doc['plans'])} plans, {len(doc['materials'])} materials: "
                                     + (f"{len(wrong)} faults" if wrong else "holds")]))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
