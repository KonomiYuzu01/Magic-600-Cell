"""The one table of everything that a colour means, and its check (K2's picks of 25 December 2026, section 4).

  python tools/design/colour_meanings.py --check   verify the table and its page; write nothing
  python tools/design/colour_meanings.py --write   put today's colours into the table and write the page, then check

The table is docs/architecture/1.0/design/colour-meanings.json and the page is colour-meanings.md beside it. A row is
one meaning. It holds its colours in three stages for both themes:

  today   what tools/looklab/data/design/ gives now (read from the theme files, never typed);
  picked  what the owner picked, stated by the option or read from its drawing;
  next    the proposal where there is one, else the picked colour, else today's.

Nothing in the product reads this table yet. The check refuses, at the stage "next":

  1. a colour in the theme files (a role, a scene's ground, a class of a sticker palette) that no row holds, or two;
  2. two meanings in one place that are too close, unless both rows name what else carries them, and not the same
     thing. Two rows of one family (stickers, words in scripts, charts, ...) are never excused: colour is their job;
  3. a sticker colour in light that is too close to another one in shade (Graphite keeps 96%, Paper 82%);
  4. text or a mark without the contrast it needs on its ground, and a mark on stickers that needs an edge in the
     ground's colour and has none;
  5. a proposal without a reason or without its state, and a Graphite sticker that loses more than 4%.

Distance is OKLab's, at least 0.09 in normal sight and 0.045 in each simulated one. These are the product's own bars
(StickerPalette.Needed and NeededSimulated in Gallery.cs), and ADR-D01.52 designs the palette in OKLab. CIEDE2000 would
be a second measure beside it, with bars nobody has tried here. Colour blindness is simulated as the product does it:
Machado, Oliveira and Fernandes (2009), severity 1, on linear RGB. Contrast is WCAG 2's ratio: 4.5 for text and 3 for
marks (success criteria 1.4.3 and 1.4.11), and more where system.json's own rule for the pair asks more.

Computed from colour values only: this is no evidence about a screen, an eye or the renderer.
"""
from __future__ import annotations

import argparse
import itertools
import json
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "tools/looklab/data/design"
TABLE = ROOT / "docs/architecture/1.0/design/colour-meanings.json"
PAGE = TABLE.with_suffix(".md")

THEMES = ("graphite", "paper")
STAGES = ("today", "picked", "next")
VISIONS = ("normal", "protan", "deutan", "tritan")
NEEDED, NEEDED_SIMULATED = .09, .045
CONTRAST = {"text": 4.5, "mark": 3.0}
# What a row's colour paints. Only the uses in CONTRAST have a contrast rule: a ground carries the others, a line
# between regions is decoration, and WCAG exempts the text of a control that cannot be used.
USES = (*CONTRAST, "ground", "line", "sticker", "off")
CARRIERS = ("shape", "sign", "place", "word")
BASES = ("stated", "drawing")
MATRICES = {
    "protan": (.152286, 1.052583, -.204868, .114503, .786281, .099216, -.003882, -.048116, 1.051998),
    "deutan": (.367322, .860646, -.227968, .280085, .672501, .047413, -.011820, .042940, .968881),
    "tritan": (1.255528, -.076749, -.178779, -.078411, .930809, .147602, .004733, .691367, .303900),
}


# ---- colour ----------------------------------------------------------------------------------------------------------
def encode(v: float) -> float:
    return 12.92 * v if v <= .0031308 else 1.055 * v ** (1 / 2.4) - .055


def decode(v: float) -> float:
    return v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4


def rgb(colour: str) -> tuple[float, ...]:
    return tuple(int(colour[i:i + 2], 16) / 255 for i in (1, 3, 5))


def hexed(colour) -> str:
    return "#" + "".join(f"{round(min(1.0, max(0.0, v)) * 255):02x}" for v in colour)


def oklch(l: float, c: float, h: float) -> tuple[float, ...]:
    """sRGB as Oklch.ToSrgb gives it (Tokens.cs): the chroma shrinks until the colour is in the gamut."""
    def linear(chroma: float) -> list[float]:
        a, b = chroma * math.cos(math.radians(h)), chroma * math.sin(math.radians(h))
        x = (l + .3963377774 * a + .2158037573 * b) ** 3
        y = (l - .1055613458 * a - .0638541728 * b) ** 3
        z = (l - .0894841775 * a - 1.2914855480 * b) ** 3
        return [4.0767416621 * x - 3.3077115913 * y + .2309699292 * z,
                -1.2684380046 * x + 2.6097574011 * y - .3413193965 * z,
                -.0041960863 * x - .7034186147 * y + 1.7076147010 * z]

    def outside(values: list[float]) -> bool:
        return any(v < -1e-6 or v > 1 + 1e-6 for v in values)

    low, high = 0.0, max(0.0, c)
    values = linear(high)
    if outside(values):
        for _ in range(24):
            middle = (low + high) / 2
            low, high = (low, middle) if outside(linear(middle)) else (middle, high)
        values = linear(low)
    return tuple(encode(min(1.0, max(0.0, v))) for v in values)


def oklab(colour) -> tuple[float, float, float]:
    r, g, b = (decode(v) for v in colour)
    l = (.4122214708 * r + .5363325363 * g + .0514459929 * b) ** (1 / 3)
    m = (.2119034982 * r + .6806995451 * g + .1073969566 * b) ** (1 / 3)
    s = (.0883024619 * r + .2817188376 * g + .6299787005 * b) ** (1 / 3)
    return (.2104542553 * l + .7936177850 * m - .0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + .4505937099 * s,
            .0259040371 * l + .7827717662 * m - .8086757660 * s)


def simulate(colour, vision: str) -> tuple[float, ...]:
    if vision == "normal":
        return tuple(colour)
    m, light = MATRICES[vision], [decode(v) for v in colour]
    return tuple(encode(min(1.0, max(0.0, sum(m[3 * i + k] * light[k] for k in range(3))))) for i in range(3))


def distances(a: str, b: str, shade: float = 1.0) -> dict[str, float]:
    """The OKLab distance in each sight; `shade` is the part of its brightness that b keeps."""
    dark = tuple(v * shade for v in rgb(b))
    return {v: math.dist(oklab(simulate(rgb(a), v)), oklab(simulate(dark, v))) for v in VISIONS}


def too_close(found: dict[str, float]) -> list[str]:
    return [v for v in VISIONS if found[v] < (NEEDED if v == "normal" else NEEDED_SIMULATED)]


def contrast(a: str, b: str) -> float:
    x, y = (.2126 * decode(r) + .7152 * decode(g) + .0722 * decode(b_) for r, g, b_ in (rgb(a), rgb(b)))
    return (max(x, y) + .05) / (min(x, y) + .05)


# ---- the theme files -------------------------------------------------------------------------------------------------
def shipped(data: Path = DATA) -> dict[str, dict[str, str]]:
    """Every colour of the theme files at its shipped knobs, by theme: `<role>`, `scene.<look>` and
    `<palette>/<class>`, where the palettes of a family hold the same classes in one order."""
    found: dict[str, dict[str, str]] = {}
    palettes = json.loads((data / "palettes.json").read_text(encoding="utf-8"))["palettes"]
    for path in sorted((data / "themes").glob("*.json")):
        theme = json.loads(path.read_text(encoding="utf-8"))
        knobs = {name: knob["value"] for name, knob in theme["knobs"].items()}
        out: dict[str, str] = {}
        exact: dict[str, tuple[float, ...]] = {}
        mixes = {}
        for role, source in theme["roles"].items():
            if isinstance(source, dict):
                mixes[role] = source
                continue
            ramp, step = source.split(".")
            hue = knobs["accentHue"] if ramp == "accent" else theme["ramps"][ramp]["hue"]
            light = min(1.0, max(0.0, .5 + (theme["ladder"][int(step)] - .5) * knobs["contrast"] + knobs["tone"]))
            light = knobs["blackLevel"] + (1 - knobs["blackLevel"]) * light
            exact[role] = oklch(light, theme["ramps"][ramp]["chroma"], hue)
        for role, source in mixes.items():
            (a, b), t = (exact[r] for r in source["mix"]), min(1.0, max(0.0, knobs[source["knob"]] * source["scale"]))
            exact[role] = tuple(x + (y - x) * t for x, y in zip(a, b))
        for role, value in exact.items():
            out[role] = hexed(value)
        for look, values in theme["sceneLooks"].items():
            out["scene." + look] = hexed(oklch(values["bgLightness"], values["bgTint"], values["bgHue"]))
        for palette in palettes:
            if palette["family"] == theme["id"]:
                for i, colour in enumerate(palette["colours"], 1):
                    out[f"{palette['id']}/{i}"] = hexed(oklch(*colour))
        found[theme["id"]] = out
    return found


# ---- the table -------------------------------------------------------------------------------------------------------
class Table:
    def __init__(self, data: dict, files: dict[str, dict[str, str]], rules: list[dict]):
        self.data, self.files, self.rules = data, files, rules
        self.rows: list[dict] = data["rows"]
        self.by_id = {row["id"]: row for row in self.rows}
        self.places = {place["id"]: place for place in data["places"]}
        self.families = {family["id"]: family for family in data["families"]}
        self.hues = data["hues"]

    def tokens(self, row: dict, theme: str) -> list[str]:
        """The names in this theme's files that the row holds; `*/3` is class 3 of each of the theme's palettes."""
        names = []
        for token in row["tokens"]:
            names += ([n for n in self.files[theme] if n.endswith(token[1:])] if token.startswith("*/") else [token])
        return names

    def current(self, row: dict, theme: str) -> list[str]:
        """The colours the files give the row's tokens; of the sticker palettes only the one that ships first."""
        names = self.tokens(row, theme)
        if row["tokens"] and row["tokens"][0].startswith("*/"):
            names = names[:1]
        return list(dict.fromkeys(self.files[theme][n] for n in names if n in self.files[theme]))

    def value(self, text: str, theme: str) -> str:
        return self.hues[text[4:]][theme] if text.startswith("hue:") else text

    def colours(self, row: dict, theme: str, stage: str) -> list[str]:
        """The row's colours at a stage: several only where today's files give one meaning several."""
        entry = row[theme]
        for name in {"today": (), "picked": ("picked",), "next": ("proposed", "picked")}[stage]:
            if entry.get(name):
                return [self.value(entry[name], theme)]
        return list(entry["today"])

    def painted(self, row: dict, theme: str, stage: str) -> list[str]:
        """Its own colours and, after the picks, those it borrows: the accent takes the colour of the thing in hand."""
        lent = [self.by_id[r] for r in row.get("takes", ()) if stage != "today"]
        return list(dict.fromkeys(c for r in (row, *lent) for c in self.colours(r, theme, stage)))

    def needed(self, row: dict, place: str) -> float:
        """The contrast the row needs in a place: its use's, or more by system.json's rule for the two tokens."""
        ground = self.by_id[self.places[place]["ground"]]["tokens"]
        return max([CONTRAST[row["use"]]] + [rule["minimum"] for rule in self.rules
                                             if rule["text"] in row["tokens"] and rule["surface"] in ground])

    def edged(self, row: dict, stage: str) -> bool:
        return row.get("edge") in {"today": (), "picked": ("picked",), "next": ("picked", "proposed")}[stage]


def names_problems(table: Table) -> list[str]:
    """What must hold before anything can be measured."""
    found = []
    if len(table.by_id) != len(table.rows):
        found.append("two rows have one id")
    for row in table.rows:
        name = row["id"]
        for place in row["places"]:
            if place not in table.places:
                found.append(f"{name}: no place is named {place}")
        if row["use"] not in USES:
            found.append(f"{name}: {row['use']} is no use of a colour")
        if row.get("family") and row["family"] not in table.families:
            found.append(f"{name}: no family is named {row['family']}")
        for other in (row.get("same_as") or row["id"], *row.get("takes", ())):
            if other not in table.by_id:
                found.append(f"{name}: no row is named {other}")
        carrier = row["carrier"]
        if carrier is not None and (carrier["by"] not in CARRIERS or not carrier["is"]):
            found.append(f"{name}: a carrier is one of {', '.join(CARRIERS)}, in words")
        if not row["source"]:
            found.append(f"{name}: names no clause or pick")
        for theme in THEMES:
            entry = row[theme]
            values = [*entry["today"], *(entry[k] for k in ("picked", "proposed") if entry.get(k))]
            for text in values:
                if not (re.fullmatch(r"#[0-9a-f]{6}", text) or text[:4] == "hue:" and text[4:] in table.hues):
                    found.append(f"{name}, {theme}: {text} is no colour")
            if entry.get("picked") and entry.get("basis") not in BASES:
                found.append(f"{name}, {theme}: say whether the option states the picked colour or only draws it")
            if entry.get("proposed") and not entry.get("why"):
                found.append(f"{name}, {theme}: a proposal needs a reason")
            if entry.get("proposed") and entry.get("state") not in ("open", "accepted"):
                found.append(f"{name}, {theme}: a proposal is open until the owner accepts it")
    for place in table.places.values():
        if place["ground"] not in table.by_id:
            found.append(f"place {place['id']}: no row is named {place['ground']}")
    return found


def token_problems(table: Table) -> list[str]:
    found = []
    for theme in sorted(set(table.files) | set(THEMES)):
        if theme not in THEMES or theme not in table.files:
            found.append(f"{theme}: the table and the theme files do not hold the same themes")
            continue
        holders: dict[str, list[str]] = {}
        for row in table.rows:
            names = table.tokens(row, theme)
            if row["tokens"] and not names:
                found.append(f"{row['id']}: {theme} has no colour {row['tokens'][0]}")
            for token in names:
                holders.setdefault(token, []).append(row["id"])
                if token not in table.files[theme]:
                    found.append(f"{row['id']}: {theme} has no colour {token}")
            if row[theme]["today"] != table.current(row, theme):
                found.append(f"{row['id']}, {theme}: today's colour is not the files'; run "
                             "tools/design/colour_meanings.py --write")
        for token in table.files[theme]:
            rows = holders.get(token, [])
            if not rows:
                found.append(f"{theme}: {token} ({table.files[theme][token]}) has no row")
            elif len(rows) > 1:
                found.append(f"{theme}: {token} is in {len(rows)} rows: {', '.join(rows)}")
    return found


def near_pairs(table: Table, theme: str, stage: str) -> list[dict]:
    """Every two meanings of one place that are too close, and whether something else tells them apart."""
    found = []
    shown = [row for row in table.rows if row["use"] not in ("ground", "line")]
    for a, b in itertools.combinations(shown, 2):
        family = a.get("family") if a.get("family") == b.get("family") else None
        places = [p for p in a["places"] if p in b["places"]]
        if not places or b.get("same_as") == a["id"] or a.get("same_as") == b["id"]:
            continue
        worst = None
        for x, y in itertools.product(table.colours(a, theme, stage), table.colours(b, theme, stage)):
            measured = distances(x, y)
            if too_close(measured) and (worst is None or measured["normal"] < worst[2]["normal"]):
                worst = (x, y, measured)
        if worst:
            apart = not family and a["carrier"] and b["carrier"] and a["carrier"] != b["carrier"]
            found.append({"a": a["id"], "b": b["id"], "places": places, "colours": worst[:2], "distances": worst[2],
                          "sights": too_close(worst[2]), "excused": bool(apart), "family": family})
    return found


def shade_problems(table: Table, theme: str, stage: str) -> list[str]:
    """Rule 3. Today a face keeps only half of its brightness, so the rule asks the picked colours alone."""
    keeps = table.families["stickers"]["keeps"][theme]
    rows = [r for r in table.rows if r.get("family") == "stickers" and stage != "today"]
    found = []
    for a, b in itertools.permutations(rows, 2):
        (x,), (y,) = (table.colours(r, theme, stage)[:1] for r in (a, b))
        sights = too_close(distances(x, y, keeps))
        if sights:
            found.append(f"{theme}: {a['id']} {x} and {b['id']} {y} at {keeps:.0%} look alike ({', '.join(sights)})")
    return found


def contrast_problems(table: Table, theme: str, stage: str) -> list[str]:
    found, bare = [], {}
    stickers = [r for r in table.rows if r.get("family") == "stickers"]
    for row in table.rows:
        if row["use"] not in CONTRAST:
            continue
        for place, colour in itertools.product(row["places"], table.painted(row, theme, stage)):
            needed = table.needed(row, place)
            under = table.by_id[table.places[place]["ground"]]
            for ground in table.painted(under, theme, stage):
                ratio = contrast(colour, ground)
                if ratio < needed:
                    found.append(f"{theme}: {row['id']} {colour} on {under['id']} {ground} has {ratio:.2f}:1 of "
                                 f"{needed:g}:1 ({place})")
            if table.places[place].get("stickers") and row["use"] == "mark" and not table.edged(row, stage):
                least = min(contrast(colour, table.colours(r, theme, stage)[0]) for r in stickers)
                if least < needed:
                    bare.setdefault(place, []).append(f"{row['id']} {colour} {least:.2f}:1")
    return list(dict.fromkeys(found)) + [
        f"{theme}: marks without an edge fall under 3:1 on some sticker in {place}: {', '.join(marks)}"
        for place, marks in bare.items()]


def proposal_problems(table: Table) -> list[str]:
    found = []
    for row in table.rows:
        if row.get("same_as"):
            for theme in THEMES:
                mine, other = (table.colours(r, theme, "next") for r in (row, table.by_id[row["same_as"]]))
                if mine != other:
                    found.append(f"{theme}: {row['id']} means what {row['same_as']} means and has another colour")
        entry = row["graphite"]
        if row.get("family") == "stickers" and entry.get("proposed"):
            pairs = zip(rgb(table.value(entry["proposed"], "graphite")), rgb(entry["picked"]))
            if any(new > old + 1e-9 or new < .96 * old - 1 / 255 for new, old in pairs):
                found.append(f"{row['id']}: Graphite's mineral colours stay and may lose at most 4% of their brightness")
    return found


def pair_text(theme: str, pair: dict) -> str:
    sights = ", ".join(f"{v} {pair['distances'][v]:.3f}" for v in pair["sights"])
    return (f"{theme}: {pair['a']} {pair['colours'][0]} and {pair['b']} {pair['colours'][1]} are too close in "
            f"{pair['places'][0]} ({sights})")


def clashes(table: Table, stage: str) -> list[str]:
    """Rules 2 to 4 at a stage."""
    found = []
    for theme in THEMES:
        found += [pair_text(theme, p) for p in near_pairs(table, theme, stage) if not p["excused"]]
        found += shade_problems(table, theme, stage) + contrast_problems(table, theme, stage)
    return found


def refusals(table: Table) -> list[str]:
    return names_problems(table) or token_problems(table) + proposal_problems(table) + clashes(table, "next")


# ---- the page --------------------------------------------------------------------------------------------------------
def shown(table: Table, row: dict, theme: str) -> tuple[str, str]:
    """Today's colour and the next one with its state, as the page prints them."""
    entry = row[theme]
    today = " ".join(f"`{c}`" for c in entry["today"]) or "none"
    if entry.get("proposed"):
        text = f"`{table.value(entry['proposed'], theme)}` {entry['state']}, proposed"
        if entry.get("picked"):
            text += f" ({'picked' if entry['basis'] == 'stated' else 'the drawing has'} `{entry['picked']}`)"
        return today, text
    if entry.get("picked"):
        return today, f"`{entry['picked']}` " + ("picked" if entry["basis"] == "stated" else
                                                 "open, from the option's drawing")
    return today, "as today" if entry["today"] else "no colour of its own"


def page(table: Table) -> str:
    data = table.data
    out = ["# What every colour means", "",
           "Made by `python tools/design/colour_meanings.py --write` from "
           "[colour-meanings.json](colour-meanings.json); change the table, not this page.", "",
           "\n\n".join(data["about"]), "",
           "## The bars", "",
           f"- **Apart.** Two meanings in one place differ by at least {NEEDED} in OKLab in normal sight and by at least "
           f"{NEEDED_SIMULATED} under each simulated colour blindness. These are the sticker palette's own bars in the "
           "product. Rows whose shape, sign, place or word differs are excused; two rows of one family never are.",
           "- **Colour blindness.** Protanopia, deuteranopia and tritanopia after Machado, Oliveira and Fernandes (2009), "
           "severity 1, on linear RGB, as the product simulates them.",
           "- **Contrast.** WCAG 2: 4.5:1 for text and 3:1 for marks, and 7:1 for the main text where the design system "
           "asks it (`system.json`). A mark on stickers needs 3:1 against all eight colours or an edge in the ground's colour.",
           "- **Shade.** A sticker colour in full light and any other one in the deepest shade stay apart: "
           + ", ".join(f"{t.capitalize()} keeps {k:.0%}" for t, k in table.families["stickers"]["keeps"].items()) + ".",
           "", "The numbers come from colour values alone. They are no evidence about a screen, an eye or the renderer, "
           "and they hold for the shipped knobs, not for a user's own settings.", ""]
    out += ["## Eight hues", "", "Most coloured marks take one of these eight. `hue:` in the table names them, so a hue "
            "is changed in one line. All eight are open proposals. The occupant of the Target, what is left of an orbit, a "
            "goal that is not met and a search at its budget keep today's orange tones.", "",
            "| Hue | Graphite | Paper | It says |", "| --- | --- | --- | --- |"]
    for name, hue in table.hues.items():
        users = [r["meaning"].split(".")[0] for r in table.rows
                 if any(r[t].get("proposed") == "hue:" + name for t in THEMES)]
        out.append(f"| {name} | `{hue['graphite']}` | `{hue['paper']}` | {'; '.join(users)} |")
    out += ["", "## Places", "", "Two meanings are compared where they can stand in one place.", "",
            "| Place | What it is | Its ground |", "| --- | --- | --- |"]
    out += [f"| {p['id']} | {p['what']} | {p['ground']} |" for p in data["places"]]
    out += ["", "## The table", ""]
    for group, title in data["groups"].items():
        rows = [r for r in table.rows if r["group"] == group]
        out += [f"### {title}", "", "| Meaning | Where | Graphite today | Graphite next | Paper today | Paper next | "
                "Beside colour | Source |", "| --- | --- | --- | --- | --- | --- | --- | --- |"]
        for row in rows:
            carrier = f"{row['carrier']['by']}: {row['carrier']['is']}" if row["carrier"] else "nothing"
            meaning = f"**{row['id']}** {row['meaning']}" + (f" *{row['note']}*" if row.get("note") else "")
            cells = [meaning, ", ".join(row["places"]) or "-",
                     *shown(table, row, "graphite"), *shown(table, row, "paper"), carrier, "; ".join(row["source"])]
            out.append("| " + " | ".join(cells) + " |")
        out.append("")
    out += ["## Which tokens a row holds", "", "| Row | Tokens of the theme files |", "| --- | --- |"]
    out += [f"| {r['id']} | {', '.join(f'`{t}`' for t in r['tokens'])} |" for r in table.rows if r["tokens"]]
    out += ["", "## Proposals", "", "Each is open: the owner decides on looks.", "", "| Row | Theme | Why |",
            "| --- | --- | --- |"]
    for row in table.rows:
        reasons = {t: row[t]["why"] for t in THEMES if row[t].get("proposed")}
        if len(set(reasons.values())) == 1 and len(reasons) == 2:
            out.append(f"| {row['id']} | both | {reasons['graphite']} |")
        else:
            out += [f"| {row['id']} | {t.capitalize()} | {why} |" for t, why in reasons.items()]
    edges = [r["id"] for r in table.rows if r.get("edge") == "proposed"]
    out += ["", "An edge in the ground's colour is proposed for these marks, because no single colour stands out from "
            f"all eight sticker colours: {', '.join(edges)}.", ""]
    split = [(r["id"], t, r[t]["today"]) for r in table.rows for t in THEMES if len(r[t]["today"]) > 1]
    out += ["## One meaning with several colours today", "", "| Row | Theme | Colours |", "| --- | --- | --- |"]
    out += [f"| {i} | {t.capitalize()} | {' '.join(f'`{c}`' for c in colours)} |" for i, t, colours in split]
    for stage, title in (("today", "Clashes today"), ("picked", "Clashes of the picked colours")):
        found = clashes(table, stage)
        out += ["", f"## {title}", "", f"{len(found)} findings. The proposals above remove them.", ""]
        out += [f"- {text}" for text in found]
    out += ["", "## Close colours that something else tells apart", "", "After the proposals. Both rows name another "
            "carrier, so none of these is refused; the shapes have to do the work here.", ""]
    for theme in THEMES:
        close: dict[str, list[str]] = {}
        for pair in near_pairs(table, theme, "next"):
            if pair["excused"]:
                close.setdefault(pair["a"], []).append(pair["b"])
        out += [f"**{theme.capitalize()}**", ""] + [f"- {a}: {', '.join(b)}" for a, b in close.items()] + [""]
    return "\n".join(out).rstrip("\n") + "\n"


def load(path: Path = TABLE, data: Path = DATA) -> Table:
    rules = json.loads((data / "system.json").read_text(encoding="utf-8"))["contrast"]
    return Table(json.loads(path.read_text(encoding="utf-8")), shipped(data), rules)


def dumped(data: dict) -> str:
    """JSON with one line for each field of a row, so that a change of one colour is a change of one line."""
    lines = ["{"]
    for key, value in data.items():
        if isinstance(value, list) and value and isinstance(value[0], dict):
            items = []
            for item in value:
                fields = [f"   {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in item.items()]
                items.append("  {\n" + ",\n".join(fields) + "\n  }")
            lines.append(f" {json.dumps(key)}: [\n" + ",\n".join(items) + "\n ],")
        elif isinstance(value, dict):
            fields = [f"  {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in value.items()]
            lines.append(f" {json.dumps(key)}: {{\n" + ",\n".join(fields) + "\n },")
        else:
            lines.append(f" {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)},")
    lines[-1] = lines[-1].rstrip(",")
    return "\n".join([*lines, "}"]) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    args = parser.parse_args(argv)
    table = load()
    if args.write:
        for row in table.rows:
            for theme in THEMES:
                row[theme]["today"] = table.current(row, theme)
        TABLE.write_text(dumped(table.data), encoding="utf-8", newline="\n")
    problems = refusals(table)
    if args.write and not names_problems(table):
        PAGE.write_text(page(table), encoding="utf-8", newline="\n")
    elif not problems and (not PAGE.exists() or PAGE.read_text(encoding="utf-8") != page(table)):
        problems.append(f"{PAGE.name}: not current; run tools/design/colour_meanings.py --write")
    for problem in problems:
        print(problem)
    print(f"{len(table.rows)} meanings, {len(problems)} refused")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
