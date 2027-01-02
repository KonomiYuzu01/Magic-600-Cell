"""Shared stroke-building primitives and S6.4 kind-ground builders for Magic 600 Cell signs."""

from __future__ import annotations

import math
from typing import Any

Stroke = dict[str, Any]


def _num(v: float, simple: bool = False) -> int | float:
    if simple:
        iv = int(round(v))
        return iv
    hv = round(v * 2.0) / 2.0
    return int(hv) if hv == int(hv) else hv


def _deg(a: float) -> int | float:
    hv = round(a * 2.0) / 2.0
    return int(hv) if hv == int(hv) else hv


def move(x: float, y: float, ink: str = "ink", simple: bool = False, pen: float | None = None) -> Stroke:
    s: Stroke = {"op": "move", "x": _num(x, simple), "y": _num(y, simple), "ink": ink}
    if pen is not None:
        s["pen"] = pen
    return s


def line_to(x: float, y: float, ink: str = "ink", simple: bool = False) -> Stroke:
    return {"op": "line", "x": _num(x, simple), "y": _num(y, simple), "ink": ink}


def close(ink: str = "ink") -> Stroke:
    return {"op": "close", "ink": ink}


def fill(ink: str = "part") -> Stroke:
    return {"op": "fill", "ink": ink}


def dot(x: float, y: float, r: float = 1.0, ink: str = "ink", simple: bool = False) -> Stroke:
    # Dot radius allows half-units even in simple
    rv = round(r * 2.0) / 2.0
    rv_out: int | float = int(rv) if rv == int(rv) else rv
    return {"op": "dot", "x": _num(x, simple), "y": _num(y, simple), "r": rv_out, "ink": ink}


def arc(
    cx: float,
    cy: float,
    r: float,
    a0: float,
    a1: float,
    ink: str = "ink",
    simple: bool = False,
    pen: float | None = None,
) -> Stroke:
    s: Stroke = {
        "op": "arc",
        "cx": _num(cx, simple),
        "cy": _num(cy, simple),
        "r": _num(r, simple),
        "a0": _deg(a0),
        "a1": _deg(a1),
        "ink": ink,
    }
    if pen is not None:
        s["pen"] = pen
    return s


def circle(cx: float, cy: float, r: float, ink: str = "ink", simple: bool = False, pen: float | None = None) -> list[Stroke]:
    return [arc(cx, cy, r, 0, 360, ink=ink, simple=simple, pen=pen)]


def seg(x0: float, y0: float, x1: float, y1: float, ink: str = "ink", simple: bool = False, pen: float | None = None) -> list[Stroke]:
    return [move(x0, y0, ink=ink, simple=simple, pen=pen), line_to(x1, y1, ink=ink, simple=simple)]


def poly(pts: list[tuple[float, float]], ink: str = "ink", closed: bool = False, filled: bool = False, simple: bool = False, pen: float | None = None) -> list[Stroke]:
    out = [move(pts[0][0], pts[0][1], ink=ink, simple=simple, pen=pen)]
    for x, y in pts[1:]:
        out.append(line_to(x, y, ink=ink, simple=simple))
    if filled:
        out.append(fill(ink=ink))
    elif closed:
        out.append(close(ink=ink))
    return out


def rect(
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    ink: str = "ink",
    style: str = "plain",
    filled: bool = False,
    simple: bool = False,
    chamfer: float | None = None,
    radius: float | None = None,
    pen: float | None = None,
) -> list[Stroke]:
    """Style-aware rectangle: plain=sharp, graphite=chamfered, paper=rounded (where space permits)."""
    w = x1 - x0
    h = y1 - y0
    if style == "graphite":
        c = chamfer if chamfer is not None else (1.0 if simple else 2.0)
        if w >= 2 * c + (2 if simple else 3) and h >= 2 * c + (2 if simple else 3):
            pts = [
                (x0 + c, y0),
                (x1 - c, y0),
                (x1, y0 + c),
                (x1, y1 - c),
                (x1 - c, y1),
                (x0 + c, y1),
                (x0, y1 - c),
                (x0, y0 + c),
            ]
            return poly(pts, ink=ink, closed=not filled, filled=filled, simple=simple, pen=pen)
    elif style == "paper":
        r = radius if radius is not None else (1.0 if simple else 2.0)
        if not simple and w >= 2 * r + 3 and h >= 2 * r + 3:
            out: list[Stroke] = [
                move(x0 + r, y0, ink=ink, simple=simple, pen=pen),
                line_to(x1 - r, y0, ink=ink, simple=simple),
                arc(x1 - r, y0 + r, r, 270, 360, ink=ink, simple=simple),
                line_to(x1, y1 - r, ink=ink, simple=simple),
                arc(x1 - r, y1 - r, r, 0, 90, ink=ink, simple=simple),
                line_to(x0 + r, y1, ink=ink, simple=simple),
                arc(x0 + r, y1 - r, r, 90, 180, ink=ink, simple=simple),
                line_to(x0, y0 + r, ink=ink, simple=simple),
                arc(x0 + r, y0 + r, r, 180, 270, ink=ink, simple=simple),
            ]
            out.append(fill(ink=ink) if filled else close(ink=ink))
            return out
    return poly([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], ink=ink, closed=not filled, filled=filled, simple=simple, pen=pen)


def reg_poly_pts(cx: float, cy: float, r: float, n: int, start_deg: float = -90.0, simple: bool = False) -> list[tuple[float, float]]:
    pts = []
    for i in range(n):
        ang = math.radians(start_deg + 360.0 * i / n)
        pts.append((_num(cx + r * math.cos(ang), simple), _num(cy + r * math.sin(ang), simple)))
    return pts


def wash_rect(x0: float, y0: float, x1: float, y1: float, style: str, simple: bool = False) -> list[Stroke]:
    """Subtle `part` ink wash used only in `paper` style (skipped in plain/graphite)."""
    if style != "paper":
        return []
    return poly([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], ink="part", filled=True, simple=simple)


def wash_poly(pts: list[tuple[float, float]], style: str, simple: bool = False) -> list[Stroke]:
    if style != "paper":
        return []
    return poly(pts, ink="part", filled=True, simple=simple)


def hatch_lines(lines: list[tuple[float, float, float, float]], style: str, pen: float = 0.75) -> list[Stroke]:
    """Fine print hatching (3-4 light strokes in `part` ink) used only in `paper` style."""
    if style != "paper":
        return []
    out: list[Stroke] = []
    for x0, y0, x1, y1 in lines:
        out += seg(x0, y0, x1, y1, ink="part", pen=pen)
    return out


def mirror_h(strokes: list[Stroke], grid: int) -> list[Stroke]:
    """Exact horizontal mirror across x = grid / 2."""
    out: list[Stroke] = []
    for st in strokes:
        m = dict(st)
        op = m["op"]
        if op in ("move", "line", "dot"):
            v = grid - m["x"]
            m["x"] = int(v) if v == int(v) else v
        elif op == "arc":
            v = grid - m["cx"]
            m["cx"] = int(v) if v == int(v) else v
            a0 = 180.0 - m["a0"]
            a1 = 180.0 - m["a1"]
            m["a0"] = int(a0) if a0 == int(a0) else a0
            m["a1"] = int(a1) if a1 == int(a1) else a1
        out.append(m)
    return out


# ---------------------------------------------------------------------------
# S6.4 Six Command Kind-Grounds
#   history (round), library (box), script (sheet),
#   look (eye field), preview (corner frame), protect (shield outline)
# ---------------------------------------------------------------------------

def ground_history(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 history: round ground."""
    if simple:
        out: list[Stroke] = []
        if style == "paper":
            # Subtle lower crescent wash kept small so monochrome S6.11 remains crisp
            out += poly([(5, 13), (8, 14), (11, 13), (8, 12)], ink="part", filled=True, simple=True)
        out += circle(8, 8, 7, ink="ground", simple=True)
        return out
    out = []
    if style == "paper":
        # Small top-arc wash tab inside ring
        out += poly([(9, 2.5), (15, 2.5), (14, 4.5), (10, 4.5)], ink="part", filled=True)
    out += circle(12, 12, 10, ink="ground")
    if style == "graphite":
        # Engraved cardinal index ticks on the round bezel
        out += seg(12, 1.5, 12, 3, ink="ground")
        out += seg(12, 21, 12, 22.5, ink="ground")
    return out


def ground_way(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 history, for the three that go along it (undo, redo, roll): the line they stand on, in place of the round."""
    return seg(4, 14, 12, 14, ink="ground", simple=True) if simple else seg(7, 20, 17, 20, ink="ground")


def ground_library(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 library: box ground."""
    if simple:
        out: list[Stroke] = []
        if style == "paper":
            out += poly([(2, 2), (5, 2), (2, 5)], ink="part", filled=True, simple=True)
        out += rect(1, 1, 15, 15, ink="ground", style=style, simple=True, chamfer=1)
        return out
    out = []
    if style == "paper":
        out += poly([(3, 3), (7.5, 3), (3, 7.5)], ink="part", filled=True)
    out += rect(2, 2, 22, 22, ink="ground", style=style, chamfer=2.5, radius=2.5)
    return out


def ground_script(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 script: dog-eared sheet ground."""
    if simple:
        out: list[Stroke] = []
        if style == "paper":
            out += poly([(11, 1), (14, 4), (11, 4)], ink="part", filled=True, simple=True)
        if style == "graphite":
            out += poly([(2, 1), (11, 1), (14, 4), (14, 15), (3, 15), (2, 14)], ink="ground", closed=True, simple=True)
        else:
            out += poly([(2, 1), (11, 1), (14, 4), (14, 15), (2, 15)], ink="ground", closed=True, simple=True)
        out += poly([(11, 1), (11, 4), (14, 4)], ink="ground", simple=True)
        return out
    out = []
    if style == "paper":
        out += poly([(16.5, 2), (20.5, 6), (16.5, 6)], ink="part", filled=True)
    if style == "graphite":
        out += poly(
            [(3.5, 2), (16.5, 2), (20.5, 6), (20.5, 22), (5.5, 22), (3.5, 20)],
            ink="ground", closed=True,
        )
    else:
        out += poly([(3.5, 2), (16.5, 2), (20.5, 6), (20.5, 22), (3.5, 22)], ink="ground", closed=True)
    out += poly([(16.5, 2), (16.5, 6), (20.5, 6)], ink="ground")
    return out


def ground_look(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 look: eye-field lens ground."""
    if simple:
        out: list[Stroke] = []
        if style == "graphite":
            out += poly([(1, 8), (5, 3), (11, 3), (15, 8), (11, 13), (5, 13)], ink="ground", closed=True, simple=True)
        else:
            if style == "paper":
                out += poly([(6, 11), (10, 11), (8, 12)], ink="part", filled=True, simple=True)
            out += [
                arc(8, 10, 7, 197, 343, ink="ground", simple=True),
                arc(8, 6, 7, 17, 163, ink="ground", simple=True),
            ]
        return out
    out = []
    if style == "graphite":
        out += poly([(2, 12), (7, 5), (17, 5), (22, 12), (17, 19), (7, 19)], ink="ground", closed=True)
    else:
        if style == "paper":
            out += poly([(8, 16.5), (16, 16.5), (12, 18)], ink="part", filled=True)
        out += [
            arc(12, 16.5, 11, 204, 336, ink="ground"),
            arc(12, 7.5, 11, 24, 156, ink="ground"),
        ]
    return out


def ground_preview(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 preview: four-corner frame ground."""
    if simple:
        out: list[Stroke] = []
        if style == "paper":
            out += poly([(2, 2), (4, 2), (2, 4)], ink="part", filled=True, simple=True)
            out += poly([(14, 14), (12, 14), (14, 12)], ink="part", filled=True, simple=True)
        if style == "graphite":
            # Beveled corner brackets
            out += poly([(1, 4), (1, 2), (2, 1), (4, 1)], ink="ground", simple=True)
            out += poly([(12, 1), (14, 1), (15, 2), (15, 4)], ink="ground", simple=True)
            out += poly([(15, 12), (15, 14), (14, 15), (12, 15)], ink="ground", simple=True)
            out += poly([(4, 15), (2, 15), (1, 14), (1, 12)], ink="ground", simple=True)
        else:
            out += poly([(1, 4), (1, 1), (4, 1)], ink="ground", simple=True)
            out += poly([(12, 1), (15, 1), (15, 4)], ink="ground", simple=True)
            out += poly([(15, 12), (15, 15), (12, 15)], ink="ground", simple=True)
            out += poly([(4, 15), (1, 15), (1, 12)], ink="ground", simple=True)
        return out
    out = []
    if style == "paper":
        out += poly([(3, 3), (6.5, 3), (3, 6.5)], ink="part", filled=True)
        out += poly([(21, 21), (17.5, 21), (21, 17.5)], ink="part", filled=True)
    if style == "graphite":
        out += poly([(2, 6.5), (2, 3.5), (3.5, 2), (6.5, 2)], ink="ground")
        out += poly([(17.5, 2), (20.5, 2), (22, 3.5), (22, 6.5)], ink="ground")
        out += poly([(22, 17.5), (22, 20.5), (20.5, 22), (17.5, 22)], ink="ground")
        out += poly([(6.5, 22), (3.5, 22), (2, 20.5), (2, 17.5)], ink="ground")
    else:
        out += poly([(2, 6.5), (2, 2), (6.5, 2)], ink="ground")
        out += poly([(17.5, 2), (22, 2), (22, 6.5)], ink="ground")
        out += poly([(22, 17.5), (22, 22), (17.5, 22)], ink="ground")
        out += poly([(6.5, 22), (2, 22), (2, 17.5)], ink="ground")
    return out


def ground_protect(style: str, simple: bool = False) -> list[Stroke]:
    """S6.4 protect: shield outline ground."""
    if simple:
        out: list[Stroke] = []
        if style == "paper":
            out += poly([(4, 2), (12, 2), (12, 3), (4, 3)], ink="part", filled=True, simple=True)
        if style == "graphite":
            out += poly([(3, 1), (13, 1), (14, 2), (14, 8), (8, 15), (2, 8), (2, 2)], ink="ground", closed=True, simple=True)
        else:
            out += poly([(2, 1), (14, 1), (14, 8), (8, 15), (2, 8)], ink="ground", closed=True, simple=True)
        return out
    out = []
    if style == "paper":
        out += poly([(5, 3), (19, 3), (19, 5), (5, 5)], ink="part", filled=True)
    if style == "graphite":
        out += poly(
            [(5.5, 2), (18.5, 2), (20.5, 4), (20.5, 12.5), (12, 22), (3.5, 12.5), (3.5, 4)],
            ink="ground", closed=True,
        )
    else:
        out += poly(
            [(3.5, 2), (20.5, 2), (20.5, 12.5), (12, 22), (3.5, 12.5)],
            ink="ground", closed=True,
        )
    return out
