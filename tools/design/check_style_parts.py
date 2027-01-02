"""The check of the parts of the window for the six styles (docs/progress/1.0/k2-style-parts.json).

It refuses a part without its six lines, an id, seat, state, move or shape that nobody knows, a floor plan that is
missing, does not fit, breaks a rule of K0 or strays from the still that it was read from, a material without its simple
form, and a line of code that is not where the file says. Sizes are worked out from the least sizes in the file: a pass
says that a plan can fit, not how it looks in the window.

  python tools/design/check_style_parts.py              all faults; exit 1 if there is one
  python tools/design/check_style_parts.py --table      how each plan gives way, as a Markdown table
  python tools/design/check_style_parts.py --materials  the materials of each style, as Markdown tables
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
# The ids of K0 as the window's rebuild has them. It has four more (history, problems, tasks, script_panel) that are today's
# panels and have no form of their own in a style.
K0_PARTS = set("global local further rail map gauges steps commit stops piece locks shelf source stencil timeline notebook box claim examples "
               "dial repairs capmap finish day handover help keymap console settings bar tools band keys functions".split())
K0_SEATS = set("views third corner over under aside lookup page band keys hand bar tools".split())
TBD, DRAWN = "to be designed", "drawn: "
KINDS = {"part", "element", "layer", "icon", "scene"}
FIELDS = set("id name kind seat drawn_by today states text shown count least wants points forms moves lane kin styles".split())
ROOMS = [("Solve", False), ("Solve", True), ("Write", False), ("Research", False), ("Review", False)]
CORE = {"views", "third", "corner"}   # the core draws in these: two of them never overlap, and nothing is mounted on them
GAP = 2                               # pixels between two neighbours
MAIN = {"Solve": "views", "Write": "page", "Research": "page", "Review": "page"}
MAIN_SHARE = .4                       # the share of the window's width and height that a room's main seat keeps
GONE = {"drawer"}                     # a seat that has become a drawer takes no room until it is opened
BAND_ROW = "row"                       # the band has a line of its own; in another shape it lies over the views
STAY = {"views", "corner", "band", "keys"}   # seats that never give way
VIEW = (200, 128)                     # the least size of a view in Solve
TIGHT = [960, 600, 1.5]               # the one window without room for a third view
STRAY = (.025, .03)                   # how far a place in a still may lie outside its seat: a share of the window's width and height
WHEN = {"live", "bake once", "bake once for a size"}
MATERIAL = set("id style what on inputs when size px bytes moves twin cost".split())
NOT_MEASURED = "not measured"


# ---- trees
def children(node: dict) -> list[dict]:
    if "seat" in node:
        return []
    if "base" in node:
        return [node["base"]] + [x["node"] for x in node["on"]]
    return [x[1] for x in node.get("row", node.get("col"))]


def leaves(node: dict) -> list[dict]:
    return [node] if "seat" in node else [leaf for c in children(node) for leaf in leaves(c)]


def least(node: dict, shapes: dict, given: dict, side: tuple | None = None) -> tuple[int, int]:
    """The least size of a tree, with the shapes that some seats have given way to. side: the leaf in whose place the third view opens."""
    if "seat" in node:
        shape, own = given.get(node["seat"], node["shape"]), shapes[node["seat"]]
        if shape == "beside" and shape not in own:   # a room's work with a third view at its side
            (w, h), (a, b) = own[node["shape"]], shapes["third"]["view"]
            return w + GAP + a, max(h, b)
        if shape in GONE:
            return 0, 0
        if side and side[0] is node:
            (w, h), (a, b) = own[shape], shapes["third"]["view"]
            return (max(w, a), h + GAP + b) if side[1]["side"] == "below" else (w + GAP + a, max(h, b))
        return tuple(own[shape])
    sizes = [least(c, shapes, given, side) for c in children(node)]
    if "base" in node:                # what stands on a mount, or in its hole, asks for no room of its own; without the mount it has the place alone
        if sizes[0] != (0, 0):
            return sizes[0]
        node, sizes = {"row": []}, sizes[1:]
    seen = [s for s in sizes if s != (0, 0)]
    if not seen:
        return 0, 0
    gaps, w, h = GAP * (len(seen) - 1), [s[0] for s in seen], [s[1] for s in seen]
    return (sum(w) + gaps, max(h)) if "row" in node else (max(w), sum(h) + gaps)


def most(node: dict, seat: str, box: tuple[int, int], shapes: dict, given: dict, side: tuple | None = None) -> tuple[int, int] | None:
    """The room that a seat has when all others take their least."""
    if "seat" in node:
        return box if node["seat"] == seat else None
    kids = children(node)
    for i, c in enumerate(kids):
        if not any(leaf["seat"] == seat for leaf in leaves(c)):
            continue
        if "base" in node:
            return most(c, seat, box, shapes, given, side)
        rest = [s for j, k in enumerate(kids) if j != i and (s := least(k, shapes, given, side)) != (0, 0)]
        if "row" in node:
            return most(c, seat, (box[0] - sum(s[0] + GAP for s in rest), box[1]), shapes, given, side)
        return most(c, seat, (box[0], box[1] - sum(s[1] + GAP for s in rest)), shapes, given, side)
    return None


def third(tree: dict, asked: dict) -> dict:
    """A third view opens beside the pair, or beside the work of a room whose pair is the small picture."""
    pair = any(leaf["seat"] == "views" for leaf in leaves(tree))
    return asked if pair or asked.get("views") != "beside" else {"page": "beside"}


def free(node: dict) -> list[dict]:
    """The leaves that stand on nothing."""
    return [node] if "seat" in node else free(node["base"]) if "base" in node else [leaf for c in children(node) for leaf in free(c)]


def opening(plan: dict, tree: dict, shapes: dict, given: dict, asked: dict) -> tuple | None:
    """Where the third view opens by the plan's own word: the leaf and the side. Only in the plan's own tree, and while that seat stands."""
    if asked.get("views") != "beside" or tree is not plan["tree"] or "third" not in plan:
        return None
    leaf = next(leaf for leaf in free(tree) if leaf["seat"] == plan["third"]["in"])
    return (leaf, plan["third"]) if least(leaf, shapes, given) != (0, 0) else None


def shapes_of(doc: dict, plan: dict, tree: dict, asked: dict, gives: list) -> tuple[dict, tuple | None]:
    """The shapes that seats have, and the plan's own place of the third view, with which no seat stands beside it."""
    given = {**third(tree, asked), **dict(gives)}
    side = opening(plan, tree, doc["shapes"], given, asked)
    return {s: to for s, to in given.items() if not (side and to == "beside")}, side


def fit(doc: dict, plan: dict, case: list, asked: dict = {}) -> tuple[str, list] | None:
    """How a plan fits a window: which tree, and the steps by which it gave way. None: not at all. asked: shapes that seats take."""
    box = (int(case[0] / case[2]), int(case[1] / case[2]))
    if asked and any(n < m for n, m in zip(box, plan.get("third", {}).get("from", [0, 0]))):
        return None                   # the style lets the third view go before all else
    main = None if plan["jumble"] else MAIN[plan["room"]]
    for name, tree, gives in (("", plan["tree"], plan["gives"]), (plan["small"], doc["small"][plan["small"]]["tree"], doc["small"][plan["small"]]["gives"])):
        for n in range(len(gives) + 1):
            given, side = shapes_of(doc, plan, tree, asked, gives[:n])
            w, h = least(tree, doc["shapes"], given, side)
            if w > box[0] or h > box[1]:
                continue
            seen = most(tree, main, box, doc["shapes"], given, side) if main else None
            if seen and (seen[0] < MAIN_SHARE * box[0] or seen[1] < MAIN_SHARE * box[1]):
                continue
            return name, [f"{s}: {to}" for s, to in gives[:n]]
    return None


# ---- places
def shared(length: int, shares: list[int], low: list[int]) -> list[int]:
    """A length by shares, and nothing under its least where all of them fit. The last pixels go to the largest share."""
    if sum(low) >= length:
        out = [int(n * length / max(1, sum(low))) for n in low]
    else:
        out, free = list(low), set(range(len(shares)))
        while True:
            rest, whole = length - sum(low[i] for i in range(len(shares)) if i not in free), sum(shares[i] for i in free)
            under = {i for i in free if rest * shares[i] / whole < low[i]}
            if not under:
                for i in free:
                    out[i] = int(rest * shares[i] / whole)
                break
            free -= under
    out[max(range(len(shares)), key=lambda i: shares[i])] += length - sum(out)
    return out


def lay(doc: dict, tree: dict, case: list, given: dict, side: tuple | None = None, still: bool = False) -> list[dict]:
    """The places of a plan. As K0 lays them: the band has its row or lies over the views, a third view opens where the plan says (side) or
    takes the right half of the free pair, and what stands on a mount has 5/8 of it. still: as the drawing has that instead."""
    out, text, shapes = [], case[2], doc["shapes"]
    gap, pair = int(GAP * text), [leaf for leaf in leaves(tree) if leaf["seat"] == "views"]
    loose = [id(leaf) for leaf in free(tree)]
    beside = next((leaf for leaf in pair if id(leaf) in loose), pair[0] if pair else next((leaf for leaf in leaves(tree) if leaf["seat"] == "page"), None))

    def low(node: dict) -> tuple[int, int]:
        return tuple(int(n * text) for n in least(node, shapes, given, side))

    def put(node: dict, at: tuple, mount: str | None) -> None:
        x, y, w, h = at
        if "seat" in node:
            seat, shape = node["seat"], given.get(node["seat"], node["shape"])
            if side and side[0] is node:
                own, view, i = shapes[seat][shape], shapes["third"]["view"], int(side[1]["side"] == "below")
                size = shared((w, h)[i] - gap, [100 - side[1]["share"], side[1]["share"]], [int(own[i] * text), int(view[i] * text)])[1]
                there, (x, y, w, h) = {"right": ((x + w - size, y, size, h), (x, y, w - size - gap, h)), "left": ((x, y, size, h), (x + size + gap, y, w - size - gap, h)),
                                       "below": ((x, y + h - size, w, size), (x, y, w, h - size - gap))}[side[1]["side"]]
                out.append(dict(seat="third", shape="view", parts=["further"], at=there, on=mount))
            elif shape == "beside" and node is beside:
                half = (w - gap) // 2
                out.append(dict(seat="third", shape="view", parts=["further"], at=(x + half + gap, y, w - half - gap, h), on=mount))
                w, shape = half, shape if seat == "views" else node["shape"]
            elif shape == "beside":
                shape = node["shape"]
            if seat not in ("views", "corner") or len(node["parts"]) != 2:
                out.append(dict(seat=seat, shape=shape, parts=node["parts"], at=(x, y, w, h), on=mount))
                return
            across = w >= h if seat == "corner" else shape == "row"
            one = ((w if across else h) - gap) // 2
            both = [(x, y, one, h), (x + one + gap, y, w - gap - one, h)] if across else [(x, y, w, one), (x, y + one + gap, w, h - gap - one)]
            out.extend(dict(seat=seat, shape=shape, parts=[p], at=a, on=mount) for p, a in zip(node["parts"], both))
        elif "base" in node and low(node["base"]) == (0, 0):
            put({"row": [[1, x["node"]] for x in node["on"]]}, at, mount)
        elif "base" in node:
            put(node["base"], at, mount)
            for one in node["on"]:
                a, b = low(one["node"])
                a, b = min(w, max(a, w * 5 // 8)), min(h, max(b, h * 5 // 8))
                first = one["at"].split(".")[0]
                held = leaves(node["base"])
                base = next((leaf for leaf in held if leaf["seat"] == first or first in leaf["parts"]), held[0])["seat"]
                if (a, b) != (0, 0) and low(one["node"]) != (0, 0):
                    put(one["node"], at if still else (x + (w - a) // 2, y + (h - b) // 2, a, b), base)
        else:
            row = "row" in node
            here = [c for c in node["row" if row else "col"] if low(c[1]) != (0, 0) and not (pair and c[1].get("seat") == "band" and c[1]["shape"] != BAND_ROW)]
            sizes = shared((w if row else h) - gap * max(0, len(here) - 1), [c[0] for c in here], [low(c[1])[0 if row else 1] for c in here])
            start = x if row else y
            for (_, c), size in zip(here, sizes):
                put(c, (start, y, size, h) if row else (x, start, w, size), mount)
                start += size + gap
    put(tree, (0, 0, case[0], case[1]), None)
    return out


def place_faults(doc: dict, name: str, plan: dict) -> list[str]:
    """What only a layout shows, by the rules of K0 today, in every window and with the third view asked for."""
    out = []
    for case in doc["cases"]:
        for asked in ({}, {"views": "beside"}):
            where = f"{name}: {case[0]}x{case[1]} at text {case[2]}{' with a third view' if asked else ''}"
            got = fit(doc, plan, case, asked)
            if got is None:
                first = plan.get("third", {}).get("from", [0, 0])
                if not asked or case != TIGHT and case[0] / case[2] >= first[0] and case[1] / case[2] >= first[1]:
                    out.append(f"{where}: does not fit")
                continue
            tree = doc["small"][got[0]]["tree"] if got[0] else plan["tree"]
            given, side = shapes_of(doc, plan, tree, asked, [s.split(": ") for s in got[1]])
            places = lay(doc, tree, case, given, side)
            views = [p for p in places if p["seat"] in CORE]
            if sorted(p for v in views for p in v["parts"] if p in ("global", "local")) != ["global", "local"]:
                out.append(f"{where}: the pair does not stand")
            if asked and [v["on"] for v in views if v["seat"] == "third" and v["parts"] == ["further"]] != [None]:
                out.append(f"{where}: the third view does not stand free")
            for i, v in enumerate(views):
                x, y, w, h = v["at"]
                if plan["room"] == "Solve" and not plan["jumble"] and not asked and (w < int(VIEW[0] * case[2]) or h < int(VIEW[1] * case[2])):
                    out.append(f"{where}: a view of {w}x{h}")
                for p in views[i + 1:] + [p for p in places if p["seat"] not in CORE]:
                    a, b, c, d = p["at"]
                    if a < x + w and x < a + c and b < y + h and y < b + d and v["on"] != p["seat"]:
                        out.append(f"{where}: {p['seat']} covers {v['parts'][0]}")
            for p in places if not asked else []:    # K0 halves a page for the third view, whatever the page needs
                need = doc["shapes"][p["seat"]][p["shape"]]
                if p["on"] is None and p["seat"] not in CORE and any(p["at"][2 + i] < int(need[i] * case[2]) for i in (0, 1)):
                    out.append(f"{where}: {p['seat']} has {p['at'][2]}x{p['at'][3]} and needs {need}")
    return out


def still_faults(doc: dict, name: str, tree: dict, entry: dict) -> list[str]:
    """Whether each thing that a still shows lies in the place that the plan gives it."""
    out, (w, h) = [], entry["drawn"]["at"]
    side = entry.get("third")
    into = next((leaf for leaf in free(tree) if side and leaf["seat"] == side["in"]), None)
    places: dict[str, tuple] = {}
    for p in lay(doc, tree, [w, h, 1], {}, (into, side) if into else None, still=True):
        for key in p["parts"] if p["seat"] in ("views",) else {p["seat"], *p["parts"]}:   # a still names a seat, or one part of it
            x, y, a, b = places.get(key, p["at"])     # the two pictures in the corner are one place
            c, d, e, f = p["at"]
            left, top = min(x, c), min(y, d)
            places[key] = (left, top, max(x + a, c + e) - left, max(y + b, d + f) - top)
    shown = dict(entry["drawn"]["places"], **({"third": side["drawn"]} if side else {}))
    for key, (x, y, a, b) in shown.items():
        if key not in places:
            out.append(f"{name}: the still shows {key}, the plan has no place for it")
            continue
        c, d, e, f = places[key]
        if max(c - x, x + a - c - e) > STRAY[0] * w or max(d - y, y + b - d - f) > STRAY[1] * h:
            out.append(f"{name}: {key} stands at {[x, y, a, b]} in the still and has {[c, d, e, f]} in the plan")
    why = {o["id"] for o in doc["open"]}
    for key, other in entry.get("beside", {}).items():
        x, y, a, b = other["place"]
        if other["why"] not in why:
            out.append(f"{name}: {key}: no open point {other['why']}")
        if min(x, y) < 0 or min(a, b) <= 0 or x + a > w or y + b > h:
            out.append(f"{name}: {key} lies outside the window")
    return out + [f"{name}: {p} is left out and is no part of the plan" for p in entry.get("left_out", []) if p not in [q for leaf in leaves(tree) for q in leaf["parts"]]]


def tree_faults(doc: dict, name: str, tree: dict, gives: list, room: str | None) -> list[str]:
    out, shapes = [], doc["shapes"]
    parts = {p["id"]: p for p in doc["parts"]}
    held = leaves(tree)
    for leaf in held:
        seat = leaf["seat"]
        if leaf["shape"] not in shapes.get(seat, {}):
            out.append(f"{name}: seat {seat} has no shape {leaf['shape']}")
        for p in leaf["parts"]:
            if parts.get(p, {}).get("kind") != "part":
                out.append(f"{name}: {p} is no part that has a seat")
        if {"stops", "dial"} <= set(leaf["parts"]):
            out.append(f"{name}: the slider of the preview and the dial of turns share {seat}")
        front = leaf.get("together")
        if front is not None and (len(front) < 2 or seat in ("views", "corner") or len(set(front)) < len(front) or set(front) - set(leaf["parts"])):
            out.append(f"{name}: in {seat} {' and '.join(front)} cannot stand together")
    seats = [leaf["seat"] for leaf in held]
    out += [f"{name}: seat {s} stands twice" for s in set(seats) if seats.count(s) > (2 if s in ("views", "over") else 1)]     # the pair, and the orbits and the gauges
    shown = [p for leaf in held for p in leaf["parts"]]
    out += [f"{name}: {p} stands twice" for p in set(shown) if shown.count(p) > 1]
    out += [f"{name}: no {p}" for p in ("bar", "tools", "band", "keys", "global", "local") if room and p not in shown]
    for seat, to in gives:
        if seat not in seats or not (to in GONE or to in shapes[seat]):
            out.append(f"{name}: {seat} cannot give way to {to}")
        if seat in STAY:
            out.append(f"{name}: {seat} never gives way")
    if room == "Solve" and "corner" in seats:
        out.append(f"{name}: the views are large in Solve")

    def walk(node: dict) -> None:
        for side in ("row", "col"):
            if side in node and (sum(x[0] for x in node[side]) != 100 or min(x[0] for x in node[side]) <= 0):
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
    out += [f"{s['id']}: by_rule names {i}" for s in doc["styles"] for i in s.get("by_rule", []) if i not in ids]
    out += [f"{i} stands twice" for i in {i for i in ids if ids.count(i) > 1} | {m for m in moves if moves.count(m) > 1}]
    if set(doc["seats_k0"]) != K0_SEATS:
        out.append("the seats are not those of K0")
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
        if p["seat"] is not None and p["seat"] not in K0_SEATS:
            out.append(f"{i}: seat {p['seat']}")
        if p["kind"] == "part" and p["seat"] is None:
            out.append(f"{i}: a part needs a seat")
        if not p["states"] or p["states"][0] != "rest":
            out.append(f"{i}: the first state is rest")
        for field, known in (("states", doc["states"]), ("text", doc["text_roles"]), ("forms", doc["forms"]), ("moves", moves)):
            out += [f"{i}: {field} {v}" for v in p[field] if v not in known]
        if (p["least"] is None) != (p["wants"] is None) or p["least"] and any(a > b for a, b in zip(p["least"], p["wants"])):
            out.append(f"{i}: least and wants")
        if p["least"] is None and p["kind"] == "part":
            out.append(f"{i}: a part needs a least size")
        if set(p["styles"]) != set(styles):
            out.append(f"{i}: not one line for each style")
        for s, line in p["styles"].items():
            if not line or len(line) > 220 or line != line.strip():
                out.append(f"{i}, {s}: the line")
            if (TBD in line and line != TBD) or (line.startswith(DRAWN) and line[len(DRAWN):] not in doc["sheets"]):
                out.append(f"{i}, {s}: '{TBD}' stands alone, and '{DRAWN}' names a sheet")
        if p["kin"] is not None and (p["kin"] not in ids or p["kin"] == i):
            out.append(f"{i}: kin {p['kin']}")
        if p["kin"] is None and all(v == TBD for v in p["styles"].values()):
            out.append(f"{i}: no drawing shows it and no kin is named")
        if not p["drawn_by"] and p["today"] != "nothing yet":
            out.append(f"{i}: drawn today, but by what?")
    for m in doc["moves"]:
        if not 0 <= m["calm"] <= m["full"] or not m["reduced"] or m["of"] not in ("today", "new"):
            out.append(f"move {m['id']}: calm, full or reduced form")
    scenes = {p["id"] for p in parts if p["kind"] == "scene"}
    out += [f"event {e['id']}: play {e['play']}" for e in doc["events"] if e["play"] and e["play"] not in scenes]
    for m in doc["materials"]:
        i = f"material {m.get('id')}"
        if set(m) != MATERIAL:
            out.append(f"{i}: fields {sorted(set(m) ^ MATERIAL)}")
            continue
        if m["style"] not in styles + ["all"] or m["when"] not in WHEN:
            out.append(f"{i}: style {m['style']}, {m['when']}")
        out += [f"{i}: no {field}" for field in ("what", "on", "inputs", "size", "twin", "cost") if not m[field]]
        out += [f"{i}: move {v}" for v in m["moves"] if v not in moves]
        if m["cost"] != NOT_MEASURED and "docs/" not in str(m["cost"]):
            out.append(f"{i}: a cost names the report that measured it, or is '{NOT_MEASURED}'")
        if any(len(p) != 2 or p[0] > 1920 or p[1] > 1080 for p in m["px"]):
            out.append(f"{i}: a picture larger than the window")
    for names in ([m["id"] for m in doc["materials"]], [o["id"] for o in doc["open"]]):
        out += [f"{i} stands twice" for i in sorted({i for i in names if names.count(i) > 1})]
    out += [f"no materials for {s}" for s in styles if not any(m["style"] == s for m in doc["materials"])]
    out += [f"open point {o['id']}: a style, what does not fit, and what is asked for" for o in doc["open"] if not o["styles"] or set(o["styles"]) - set(styles) or not o["what"] or not o["change"]]
    # the plans
    for name, small in doc["small"].items():
        wrong = tree_faults(doc, f"small plan {name}", small["tree"], small["gives"], None)
        out += wrong or (still_faults(doc, f"small plan {name}", small["tree"], small) if "drawn" in small else [])
    asked_for = {p["small"] for p in doc["plans"]} | {s + ".focus" for s in styles}
    out += [f"small plan {n}: no plan asks for it" for n in doc["small"] if n not in asked_for]
    have = [(p["style"], p["room"], p["jumble"]) for p in doc["plans"]]
    want = [(s, r, j) for s in styles for r, j in ROOMS]
    out += [f"no plan, or more than one: {k}" for k in want if have.count(k) != 1] + [f"a plan nobody asked for: {k}" for k in have if k not in want]
    for plan in doc["plans"]:
        name = f"{plan['style']}, {plan['room']}{' with Jumble' if plan['jumble'] else ''}"
        wrong = tree_faults(doc, name, plan["tree"], plan["gives"], plan["room"])
        if plan["small"] not in doc["small"]:
            wrong.append(f"{name}: no small plan {plan['small']}")
        if plan["jumble"]:                  # the dial of turns has the hand, so the slider goes to the column of the repairs
            seat = {p: leaf["seat"] for leaf in leaves(plan["tree"]) for p in leaf["parts"]}
            wrong += [f"{name}: {p} belongs in {s}" for p, s in (("stops", "aside"), ("repairs", "aside"), ("rail", "over"), ("gauges", "over"), ("dial", "hand")) if seat.get(p) != s]
        if wrong:
            out += wrong
            continue
        out += place_faults(doc, name, plan) + still_faults(doc, name, plan["tree"], plan)
        # the stills are taken at 1920x1080 and at 960x600: there the plan is whole, and here its small plan has taken over
        if fit(doc, plan, [1920, 1080, 1]) != ("", []):
            out.append(f"{name}: not whole at 1920x1080")
        small = doc["small"][plan["small"]]
        if "drawn" in small and fit(doc, plan, [*small["drawn"]["at"], 1]) != (plan["small"], []):
            out.append(f"{name}: at {small['drawn']['at']} it is not the small plan that the still shows")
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
        cells = []
        for case in doc["cases"]:
            got = fit(doc, plan, case)
            cells.append("does not fit" if got is None else ", ".join(([f"small plan `{got[0]}`"] if got[0] else []) + got[1]) or "whole")
        rows.append(f"| {plan['style']}, {plan['room']}{' + Jumble' if plan['jumble'] else ''} | " + " | ".join(cells) + " |")
    return "\n".join(rows)


def materials(doc: dict) -> str:
    """The materials of each style. The megabytes are those of the pictures under px, worked out and not measured."""
    out = []
    for style in ["all"] + [s["id"] for s in doc["styles"]]:
        rows = [m for m in doc["materials"] if m["style"] == style]
        size = sum(a * b * m["bytes"] for m in rows for a, b in m["px"]) / 1e6
        out += [f"## {style}: {len(rows)} materials" + (f", large pictures {size:.1f} MB at 1920x1080" if size else ""), "", "| Material | What it is | On | When | Size | Moves | Simple form | Cost |", "| --- |" + " --- |" * 7]
        out += [f"| `{m['id']}` | {m['what']} | {m['on']} | {m['when']} | {m['size']} | {', '.join(m['moves']) or 'none'} | {m['twin']} | {m['cost']} |" for m in rows] + [""]
    return "\n".join(out).rstrip()


def main() -> int:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--table", action="store_true")
    ask.add_argument("--materials", action="store_true")
    ask.add_argument("--at", metavar="COMMIT")
    ask.add_argument("--write", action="store_true", help="with --at: write the new lines and the commit into the file")
    args = ask.parse_args()
    text = PARTS.read_text(encoding="utf-8")
    doc = json.loads(text)
    if args.table or args.materials:
        sys.stdout.reconfigure(encoding="utf-8")
        print(table(doc) if args.table else materials(doc))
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
