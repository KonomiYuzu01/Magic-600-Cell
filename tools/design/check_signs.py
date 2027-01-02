#!/usr/bin/env python3
"""Check the signs of every style (docs/progress/1.0/k2-style-format.md, section 10).

    python tools/design/check_signs.py

Every meaning that the program names has a drawing, none leaves its grid, no two of a style are alike in one ink at 12 and
16 pixels, the signs of mathematics are the same in every family, and the files of the three families are, byte for byte,
what tools/design/signs/ makes. A style that says only what differs is looked at together with what it falls back to.

Standard library only. Includes a 4x4 supersampled coverage rasteriser.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"
sys.path.insert(0, str(Path(__file__).resolve().parent / "signs"))
import build_signs  # noqa: E402

VALID_INKS = frozenset({"ink", "second", "part", "ground"})
VALID_OPS = frozenset({"move", "line", "arc", "close", "dot", "fill"})
VALID_ENDS = frozenset({"butt", "square", "round"})
VALID_CORNERS = frozenset({"miter", "bevel", "round"})
EPS = 1e-6
COVERAGE_THRESHOLD = 0.25  # >= 4 of 16 subsamples
MIN_DIFF_RATIO = 0.12      # S6.11: at least 12 % of union pixels


def _is_step(val: Any, step: float) -> bool:
    if isinstance(val, bool) or not isinstance(val, (int, float)):
        return False
    if not math.isfinite(val):
        return False
    scaled = val / step
    return abs(scaled - round(scaled)) < 1e-5


def _arc_point(cx: float, cy: float, r: float, deg: float) -> tuple[float, float]:
    rad = math.radians(deg)
    return (cx + r * math.cos(rad), cy + r * math.sin(rad))


def _arc_contains_angle(angle_deg: float, a0: float, a1: float) -> bool:
    """Return True if angle_deg (any real) lies on the directed arc a0 -> a1."""
    span = a1 - a0
    if abs(span) >= 360.0 - 1e-6:
        return True
    if span > 0:
        rel = (angle_deg - a0) % 360.0
        return rel <= span + 1e-6
    else:
        rel = (a0 - angle_deg) % 360.0
        return rel <= (-span) + 1e-6


def _arc_bbox(cx: float, cy: float, r: float, a0: float, a1: float) -> tuple[float, float, float, float]:
    p0 = _arc_point(cx, cy, r, a0)
    p1 = _arc_point(cx, cy, r, a1)
    xs = [p0[0], p1[0]]
    ys = [p0[1], p1[1]]
    for cardinal in (0.0, 90.0, 180.0, 270.0):
        if _arc_contains_angle(cardinal, a0, a1):
            px, py = _arc_point(cx, cy, r, cardinal)
            xs.append(px)
            ys.append(py)
    return (min(xs), min(ys), max(xs), max(ys))


def _discretize_arc(cx: float, cy: float, r: float, a0: float, a1: float, step_deg: float = 5.0) -> list[tuple[float, float]]:
    span = a1 - a0
    steps = max(2, int(math.ceil(abs(span) / step_deg)))
    pts = []
    for i in range(steps + 1):
        deg = a0 + span * (i / steps)
        pts.append(_arc_point(cx, cy, r, deg))
    return pts


def parse_primitives(
    strokes: list[dict[str, Any]],
    default_pen: float,
) -> tuple[list[dict[str, Any]], list[str]]:
    """Convert a stroke list into concrete drawable primitives and return any syntax errors."""
    primitives: list[dict[str, Any]] = []
    errors: list[str] = []

    subpath: list[dict[str, Any]] = []
    sub_start: tuple[float, float] | None = None
    cur: tuple[float, float] | None = None
    sub_pen: float = default_pen
    sub_ink: str = "ink"

    def flush_open() -> None:
        nonlocal subpath, sub_start, cur
        if subpath:
            primitives.append({
                "kind": "stroke",
                "closed": False,
                "pen": sub_pen,
                "ink": sub_ink,
                "segs": subpath,
            })
        subpath = []
        sub_start = None
        cur = None

    for idx, st in enumerate(strokes):
        if not isinstance(st, dict):
            errors.append(f"stroke[{idx}] is not an object")
            continue
        op = st.get("op")
        ink = st.get("ink")
        if op not in VALID_OPS:
            errors.append(f"stroke[{idx}] invalid op {op!r}")
            continue
        if ink not in VALID_INKS:
            errors.append(f"stroke[{idx}] invalid ink {ink!r}")
            continue

        if op == "move":
            flush_open()
            x, y = st.get("x"), st.get("y")
            if not isinstance(x, (int, float)) or not isinstance(y, (int, float)):
                errors.append(f"stroke[{idx}] move requires numeric x, y")
                continue
            sub_pen = float(st.get("pen", default_pen))
            sub_ink = ink
            sub_start = (float(x), float(y))
            cur = sub_start
            subpath = []

        elif op == "line":
            x, y = st.get("x"), st.get("y")
            if not isinstance(x, (int, float)) or not isinstance(y, (int, float)):
                errors.append(f"stroke[{idx}] line requires numeric x, y")
                continue
            if cur is None:
                errors.append(f"stroke[{idx}] line without active subpath")
                continue
            nxt = (float(x), float(y))
            subpath.append({"type": "line", "p0": cur, "p1": nxt, "ink": ink})
            cur = nxt

        elif op == "arc":
            cx, cy, r = st.get("cx"), st.get("cy"), st.get("r")
            a0, a1 = st.get("a0"), st.get("a1")
            if not all(isinstance(v, (int, float)) for v in (cx, cy, r, a0, a1)):
                errors.append(f"stroke[{idx}] arc requires numeric cx, cy, r, a0, a1")
                continue
            if r <= 0 or abs(a1 - a0) <= EPS or abs(a1 - a0) > 360.0 + EPS:
                errors.append(f"stroke[{idx}] arc invalid radius or sweep")
                continue
            p0 = _arc_point(float(cx), float(cy), float(r), float(a0))
            p1 = _arc_point(float(cx), float(cy), float(r), float(a1))
            if cur is not None and math.hypot(cur[0] - p0[0], cur[1] - p0[1]) <= 0.05:
                subpath.append({
                    "type": "arc", "cx": float(cx), "cy": float(cy),
                    "r": float(r), "a0": float(a0), "a1": float(a1),
                    "p0": p0, "p1": p1, "ink": ink,
                })
                cur = p1
            else:
                flush_open()
                sub_pen = float(st.get("pen", default_pen))
                sub_ink = ink
                sub_start = p0
                subpath = [{
                    "type": "arc", "cx": float(cx), "cy": float(cy),
                    "r": float(r), "a0": float(a0), "a1": float(a1),
                    "p0": p0, "p1": p1, "ink": ink,
                }]
                cur = p1

        elif op == "close":
            if cur is None or sub_start is None or not subpath:
                errors.append(f"stroke[{idx}] close without active subpath")
                continue
            if math.hypot(cur[0] - sub_start[0], cur[1] - sub_start[1]) > 0.05:
                subpath.append({"type": "line", "p0": cur, "p1": sub_start, "ink": ink})
            primitives.append({
                "kind": "stroke",
                "closed": True,
                "pen": sub_pen,
                "ink": sub_ink,
                "segs": subpath,
            })
            subpath = []
            sub_start = None
            cur = None

        elif op == "fill":
            if cur is None or sub_start is None or not subpath:
                errors.append(f"stroke[{idx}] fill without active subpath")
                continue
            poly: list[tuple[float, float]] = []
            for seg in subpath:
                if seg["type"] == "line":
                    if not poly:
                        poly.append(seg["p0"])
                    poly.append(seg["p1"])
                else:
                    pts = _discretize_arc(seg["cx"], seg["cy"], seg["r"], seg["a0"], seg["a1"])
                    if not poly:
                        poly.extend(pts)
                    else:
                        poly.extend(pts[1:])
            primitives.append({
                "kind": "fill",
                "ink": ink,
                "poly": poly,
            })
            subpath = []
            sub_start = None
            cur = None

        elif op == "dot":
            flush_open()
            x, y, r = st.get("x"), st.get("y"), st.get("r")
            if not all(isinstance(v, (int, float)) for v in (x, y, r)) or r <= 0:
                errors.append(f"stroke[{idx}] dot requires numeric x, y, r > 0")
                continue
            primitives.append({
                "kind": "dot",
                "cx": float(x),
                "cy": float(y),
                "r": float(r),
                "ink": ink,
            })

    flush_open()
    return primitives, errors


def check_strokes_bounds_and_grid(
    sign_name: str,
    lod: str,
    strokes: list[dict[str, Any]],
    grid: int,
    default_pen: float,
    ends: str,
    coord_step: float,
) -> list[str]:
    """Validate coordinate grid alignment and ensure no painted part leaves [0, grid]."""
    errors: list[str] = []
    if not isinstance(strokes, list) or len(strokes) == 0:
        return [f"{sign_name}.{lod}: stroke list must be non-empty"]

    # Check grid quantization on raw stroke fields
    for idx, st in enumerate(strokes):
        if not isinstance(st, dict):
            continue
        op = st.get("op")
        if "pen" in st:
            pv = st["pen"]
            if not _is_step(pv, 0.25) or pv < 0.5 - EPS or pv > 4.0 + EPS:
                errors.append(f"{sign_name}.{lod}[{idx}]: pen {pv} out of range/step")
        if op in ("move", "line"):
            for k in ("x", "y"):
                if not _is_step(st.get(k), coord_step):
                    errors.append(f"{sign_name}.{lod}[{idx}]: {k}={st.get(k)} not on {coord_step} grid")
        elif op == "arc":
            for k in ("cx", "cy", "r"):
                if not _is_step(st.get(k), coord_step):
                    errors.append(f"{sign_name}.{lod}[{idx}]: {k}={st.get(k)} not on {coord_step} grid")
            for k in ("a0", "a1"):
                if not _is_step(st.get(k), 0.5):
                    errors.append(f"{sign_name}.{lod}[{idx}]: {k}={st.get(k)} not on 0.5 deg step")
        elif op == "dot":
            for k in ("x", "y"):
                if not _is_step(st.get(k), coord_step):
                    errors.append(f"{sign_name}.{lod}[{idx}]: {k}={st.get(k)} not on {coord_step} grid")
            if not _is_step(st.get("r"), 0.5):
                errors.append(f"{sign_name}.{lod}[{idx}]: r={st.get('r')} not on 0.5 step")

    primitives, parse_errs = parse_primitives(strokes, default_pen)
    for pe in parse_errs:
        errors.append(f"{sign_name}.{lod}: {pe}")

    lo = -EPS
    hi = float(grid) + EPS

    for pidx, prim in enumerate(primitives):
        kind = prim["kind"]
        if kind == "dot":
            cx, cy, r = prim["cx"], prim["cy"], prim["r"]
            if cx - r < lo or cx + r > hi or cy - r < lo or cy + r > hi:
                errors.append(
                    f"{sign_name}.{lod}: dot#{pidx} ({cx},{cy},r={r}) leaves [0,{grid}]"
                )
        elif kind == "fill":
            for px, py in prim["poly"]:
                if px < lo or px > hi or py < lo or py > hi:
                    errors.append(
                        f"{sign_name}.{lod}: fill#{pidx} point ({px:.2f},{py:.2f}) leaves [0,{grid}]"
                    )
                    break
        elif kind == "stroke":
            hp = prim["pen"] * 0.5
            for sidx, seg in enumerate(prim["segs"]):
                if seg["type"] == "line":
                    x0, y0 = seg["p0"]
                    x1, y1 = seg["p1"]
                    # Pad by half-pen in both axes (conservative for round/square caps & joins)
                    minx = min(x0, x1) - hp
                    maxx = max(x0, x1) + hp
                    miny = min(y0, y1) - hp
                    maxy = max(y0, y1) + hp
                    if minx < lo or maxx > hi or miny < lo or maxy > hi:
                        errors.append(
                            f"{sign_name}.{lod}: stroke#{pidx}.seg#{sidx} "
                            f"({x0},{y0})-({x1},{y1}) pen={prim['pen']} leaves [0,{grid}]"
                        )
                else:
                    bx0, by0, bx1, by1 = _arc_bbox(
                        seg["cx"], seg["cy"], seg["r"], seg["a0"], seg["a1"]
                    )
                    if bx0 - hp < lo or bx1 + hp > hi or by0 - hp < lo or by1 + hp > hi:
                        errors.append(
                            f"{sign_name}.{lod}: stroke#{pidx}.arc#{sidx} "
                            f"bbox=({bx0:.2f},{by0:.2f},{bx1:.2f},{by1:.2f}) pen={prim['pen']} leaves [0,{grid}]"
                        )
    return errors


def _point_in_poly_winding(px: float, py: float, poly: list[tuple[float, float]]) -> bool:
    """Non-zero winding rule point-in-polygon test."""
    n = len(poly)
    if n < 3:
        return False
    wn = 0
    x0, y0 = poly[-1]
    for x1, y1 in poly:
        if y0 <= py:
            if y1 > py:
                if (x1 - x0) * (py - y0) - (px - x0) * (y1 - y0) > 0:
                    wn += 1
        else:
            if y1 <= py:
                if (x1 - x0) * (py - y0) - (px - x0) * (y1 - y0) < 0:
                    wn -= 1
        x0, y0 = x1, y1
    return wn != 0


def _rasterise_segment(
    buf: bytearray,
    sub_w: int,
    scale: float,
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    half_pen: float,
    cap_start: str,
    cap_end: str,
) -> None:
    """Paint a stroked line segment into the supersampled binary buffer."""
    dx = x1 - x0
    dy = y1 - y0
    seg_len = math.hypot(dx, dy)
    hp2 = half_pen * half_pen
    pad = half_pen

    ix0 = max(0, int(math.floor((min(x0, x1) - pad) * scale)))
    ix1 = min(sub_w - 1, int(math.ceil((max(x0, x1) + pad) * scale)))
    iy0 = max(0, int(math.floor((min(y0, y1) - pad) * scale)))
    iy1 = min(sub_w - 1, int(math.ceil((max(y0, y1) + pad) * scale)))
    inv_scale = 1.0 / scale

    if seg_len < 1e-9:
        for sy in range(iy0, iy1 + 1):
            py = (sy + 0.5) * inv_scale
            dy0 = py - y0
            row = sy * sub_w
            for sx in range(ix0, ix1 + 1):
                px = (sx + 0.5) * inv_scale
                dx0 = px - x0
                if dx0 * dx0 + dy0 * dy0 <= hp2:
                    buf[row + sx] = 1
        return

    ux = dx / seg_len
    uy = dy / seg_len

    for sy in range(iy0, iy1 + 1):
        py = (sy + 0.5) * inv_scale
        vy = py - y0
        row = sy * sub_w
        for sx in range(ix0, ix1 + 1):
            if buf[row + sx]:
                continue
            px = (sx + 0.5) * inv_scale
            vx = px - x0
            proj = vx * ux + vy * uy
            if proj < -1e-9:
                if cap_start == "round":
                    if vx * vx + vy * vy <= hp2 + 1e-9:
                        buf[row + sx] = 1
                elif cap_start == "square":
                    if proj >= -half_pen - 1e-9 and abs(vx * uy - vy * ux) <= half_pen + 1e-9:
                        buf[row + sx] = 1
            elif proj > seg_len + 1e-9:
                if cap_end == "round":
                    ex = px - x1
                    ey = py - y1
                    if ex * ex + ey * ey <= hp2 + 1e-9:
                        buf[row + sx] = 1
                elif cap_end == "square":
                    if proj <= seg_len + half_pen + 1e-9 and abs(vx * uy - vy * ux) <= half_pen + 1e-9:
                        buf[row + sx] = 1
            else:
                perp = abs(vx * uy - vy * ux)
                if perp <= half_pen + 1e-9:
                    buf[row + sx] = 1


def _rasterise_arc(
    buf: bytearray,
    sub_w: int,
    scale: float,
    cx: float,
    cy: float,
    r: float,
    a0: float,
    a1: float,
    half_pen: float,
    cap_start: str,
    cap_end: str,
) -> None:
    """Paint a circular arc stroke into the supersampled binary buffer."""
    bx0, by0, bx1, by1 = _arc_bbox(cx, cy, r, a0, a1)
    pad = half_pen
    ix0 = max(0, int(math.floor((bx0 - pad) * scale)))
    ix1 = min(sub_w - 1, int(math.ceil((bx1 + pad) * scale)))
    iy0 = max(0, int(math.floor((by0 - pad) * scale)))
    iy1 = min(sub_w - 1, int(math.ceil((by1 + pad) * scale)))
    inv_scale = 1.0 / scale

    span = a1 - a0
    full_circle = abs(span) >= 360.0 - 1e-5
    r_lo = max(0.0, r - half_pen)
    r_hi = r + half_pen
    r_lo2 = r_lo * r_lo
    r_hi2 = r_hi * r_hi
    hp2 = half_pen * half_pen

    p0 = _arc_point(cx, cy, r, a0)
    p1 = _arc_point(cx, cy, r, a1)
    sign = 1.0 if span >= 0 else -1.0
    rad0 = math.radians(a0)
    rad1 = math.radians(a1)
    # Unit outward tangent at start (pointing backward along arc) and end (pointing forward along arc)
    t0x, t0y = math.sin(rad0) * sign, -math.cos(rad0) * sign
    t1x, t1y = -math.sin(rad1) * sign, math.cos(rad1) * sign

    for sy in range(iy0, iy1 + 1):
        py = (sy + 0.5) * inv_scale
        dy = py - cy
        row = sy * sub_w
        for sx in range(ix0, ix1 + 1):
            if buf[row + sx]:
                continue
            px = (sx + 0.5) * inv_scale
            dx = px - cx
            d2 = dx * dx + dy * dy
            if d2 <= r_hi2 and d2 >= r_lo2:
                if full_circle:
                    buf[row + sx] = 1
                    continue
                ang = math.degrees(math.atan2(dy, dx))
                if _arc_contains_angle(ang, a0, a1):
                    buf[row + sx] = 1
                    continue
            if not full_circle:
                # Start cap
                if cap_start == "round":
                    ex, ey = px - p0[0], py - p0[1]
                    if ex * ex + ey * ey <= hp2:
                        buf[row + sx] = 1
                        continue
                elif cap_start == "square":
                    ex, ey = px - p0[0], py - p0[1]
                    proj = ex * t0x + ey * t0y
                    if 0.0 <= proj <= half_pen and abs(ex * t0y - ey * t0x) <= half_pen:
                        buf[row + sx] = 1
                        continue
                # End cap
                if cap_end == "round":
                    ex, ey = px - p1[0], py - p1[1]
                    if ex * ex + ey * ey <= hp2:
                        buf[row + sx] = 1
                        continue
                elif cap_end == "square":
                    ex, ey = px - p1[0], py - p1[1]
                    proj = ex * t1x + ey * t1y
                    if 0.0 <= proj <= half_pen and abs(ex * t1y - ey * t1x) <= half_pen:
                        buf[row + sx] = 1


def rasterise_strokes(
    strokes: list[dict[str, Any]],
    grid: int,
    size_px: int,
    default_pen: float,
    ends: str = "butt",
    oversample: int = 4,
    ink_filter: set[str] | None = None,
) -> list[float]:
    """Rasterise strokes onto a size_px x size_px coverage grid in [0.0, 1.0].

    Uses oversample x oversample (4x4 = 16) subpixel point sampling per pixel.
    When ink_filter is None, draws all strokes in one ink (monochrome mode for S6.11).
    """
    sub_w = size_px * oversample
    scale = sub_w / float(grid)
    buf = bytearray(sub_w * sub_w)

    primitives, _ = parse_primitives(strokes, default_pen)

    for prim in primitives:
        kind = prim["kind"]
        if ink_filter is not None and prim.get("ink") not in ink_filter and kind != "stroke":
            continue

        if kind == "dot":
            cx, cy, r = prim["cx"], prim["cy"], prim["r"]
            r2 = r * r
            ix0 = max(0, int(math.floor((cx - r) * scale)))
            ix1 = min(sub_w - 1, int(math.ceil((cx + r) * scale)))
            iy0 = max(0, int(math.floor((cy - r) * scale)))
            iy1 = min(sub_w - 1, int(math.ceil((cy + r) * scale)))
            inv_scale = 1.0 / scale
            for sy in range(iy0, iy1 + 1):
                py = (sy + 0.5) * inv_scale
                dy = py - cy
                dy2 = dy * dy
                row = sy * sub_w
                for sx in range(ix0, ix1 + 1):
                    px = (sx + 0.5) * inv_scale
                    dx = px - cx
                    if dx * dx + dy2 <= r2:
                        buf[row + sx] = 1

        elif kind == "fill":
            poly = prim["poly"]
            if len(poly) < 3:
                continue
            xs = [p[0] for p in poly]
            ys = [p[1] for p in poly]
            ix0 = max(0, int(math.floor(min(xs) * scale)))
            ix1 = min(sub_w - 1, int(math.ceil(max(xs) * scale)))
            iy0 = max(0, int(math.floor(min(ys) * scale)))
            iy1 = min(sub_w - 1, int(math.ceil(max(ys) * scale)))
            inv_scale = 1.0 / scale
            for sy in range(iy0, iy1 + 1):
                py = (sy + 0.5) * inv_scale
                row = sy * sub_w
                for sx in range(ix0, ix1 + 1):
                    if buf[row + sx]:
                        continue
                    px = (sx + 0.5) * inv_scale
                    if _point_in_poly_winding(px, py, poly):
                        buf[row + sx] = 1

        elif kind == "stroke":
            hp = prim["pen"] * 0.5
            segs = prim["segs"]
            closed = prim["closed"]
            n = len(segs)
            for i, seg in enumerate(segs):
                if ink_filter is not None and seg["ink"] not in ink_filter:
                    continue
                cap0 = "round" if (closed or i > 0) else ends
                cap1 = "round" if (closed or i < n - 1) else ends
                if seg["type"] == "line":
                    _rasterise_segment(
                        buf, sub_w, scale,
                        seg["p0"][0], seg["p0"][1],
                        seg["p1"][0], seg["p1"][1],
                        hp, cap0, cap1,
                    )
                else:
                    _rasterise_arc(
                        buf, sub_w, scale,
                        seg["cx"], seg["cy"], seg["r"],
                        seg["a0"], seg["a1"],
                        hp, cap0, cap1,
                    )

    # Downsample oversample x oversample -> coverage [0.0, 1.0]
    inv_n = 1.0 / (oversample * oversample)
    cov = [0.0] * (size_px * size_px)
    for py in range(size_px):
        y_base = py * oversample
        out_row = py * size_px
        for px in range(size_px):
            x_base = px * oversample
            total = 0
            for oy in range(oversample):
                r_off = (y_base + oy) * sub_w + x_base
                for ox in range(oversample):
                    total += buf[r_off + ox]
            cov[out_row + px] = total * inv_n
    return cov


def coverage_to_mask(cov: list[float], threshold: float = COVERAGE_THRESHOLD) -> int:
    mask = 0
    for i, v in enumerate(cov):
        if v >= threshold:
            mask |= 1 << i
    return mask


def flip_mask_horizontal(mask: int, size_px: int) -> int:
    flipped = 0
    for y in range(size_px):
        row = y * size_px
        for x in range(size_px):
            if (mask >> (row + x)) & 1:
                flipped |= 1 << (row + (size_px - 1 - x))
    return flipped


def mask_diff_ratio(a: int, b: int) -> float:
    union = (a | b).bit_count()
    if union == 0:
        return 0.0
    return (a ^ b).bit_count() / float(union)


def mirror_strokes_h(strokes: list[dict[str, Any]], grid: int) -> list[dict[str, Any]]:
    """Return horizontally mirrored strokes across x = grid / 2."""
    out = []
    for st in strokes:
        m = dict(st)
        op = m["op"]
        if op in ("move", "line", "dot"):
            m["x"] = grid - m["x"]
        elif op == "arc":
            m["cx"] = grid - m["cx"]
            # Reflect angles across vertical axis: a -> 180 - a
            m["a0"] = 180.0 - m["a0"]
            m["a1"] = 180.0 - m["a1"]
        out.append(m)
    return out


def check_file(
    sign_data: dict[str, Any],
    required_meanings: set[str] | None = None,
    min_diff: float = MIN_DIFF_RATIO,
) -> dict[str, Any]:
    """Run all S6.1 and S6.11 checks on a parsed sign file dictionary.

    Returns a report dictionary with keys:
      ok: bool
      errors: list[str]
      closest: list[tuple[float, float, float, str, str]]  # (min_diff, d16, d12, name_a, name_b)
      sign_count: int
    """
    errors: list[str] = []

    if sign_data.get("format") != "magic600-style-icons":
        errors.append(f"format must be 'magic600-style-icons', got {sign_data.get('format')!r}")
    if sign_data.get("version") != 1:
        errors.append(f"version must be 1, got {sign_data.get('version')!r}")

    grid = sign_data.get("grid")
    if grid not in (16, 24):
        errors.append(f"grid must be 16 or 24, got {grid!r}")
        grid = 24
    simple_grid = sign_data.get("simpleGrid", grid)
    if simple_grid not in (12, 16, 24):
        errors.append(f"simpleGrid must be 12, 16, or 24, got {simple_grid!r}")
        simple_grid = 16

    pen = sign_data.get("pen")
    if not isinstance(pen, (int, float)) or pen <= 0:
        errors.append(f"pen must be > 0, got {pen!r}")
        pen = 1.5
    simple_pen = sign_data.get("simplePen", pen * (simple_grid / float(grid)))
    if not isinstance(simple_pen, (int, float)) or simple_pen <= 0:
        errors.append(f"simplePen must be > 0, got {simple_pen!r}")
        simple_pen = 1.25

    ends = sign_data.get("ends")
    if ends not in VALID_ENDS:
        errors.append(f"ends must be one of {sorted(VALID_ENDS)}, got {ends!r}")
        ends = "butt"
    corner = sign_data.get("corner")
    if corner not in VALID_CORNERS:
        errors.append(f"corner must be one of {sorted(VALID_CORNERS)}, got {corner!r}")

    signs = sign_data.get("signs")
    if not isinstance(signs, dict) or not signs:
        return {"ok": False, "errors": errors + ["missing or empty 'signs' object"], "closest": [], "sign_count": 0}

    # 1. Missing meanings check
    if required_meanings is not None:
        missing = sorted(required_meanings - set(signs.keys()))
        if missing:
            errors.append(f"missing {len(missing)} required meaning(s): {', '.join(missing[:10])}"
                          + (" ..." if len(missing) > 10 else ""))

    # 2. Per-sign schema, grid bounds, and rasterisation at 16 px and 12 px
    names = sorted(signs.keys())
    masks_16: dict[str, int] = {}
    masks_12: dict[str, int] = {}

    for name in names:
        entry = signs[name]
        if not isinstance(entry, dict):
            errors.append(f"{name}: entry must be an object")
            continue
        full_strokes = entry.get("full")
        simple_strokes = entry.get("simple")
        errors.extend(check_strokes_bounds_and_grid(name, "full", full_strokes, grid, float(pen), ends, 0.5))
        errors.extend(check_strokes_bounds_and_grid(name, "simple", simple_strokes, simple_grid, float(simple_pen), ends, 1.0))

        if isinstance(simple_strokes, list) and simple_strokes:
            c16 = rasterise_strokes(simple_strokes, simple_grid, 16, float(simple_pen), ends)
            c12 = rasterise_strokes(simple_strokes, simple_grid, 12, float(simple_pen), ends)
            m16 = coverage_to_mask(c16)
            m12 = coverage_to_mask(c12)
            if m16 == 0:
                errors.append(f"{name}: covers 0 pixels at 16 px")
            if m12 == 0:
                errors.append(f"{name}: covers 0 pixels at 12 px")
            masks_16[name] = m16
            masks_12[name] = m12

    # 3. Mirrored pairs check (S6.11: differs by direction alone)
    checked_mirrors: set[tuple[str, str]] = set()
    for name in names:
        entry = signs[name]
        if not isinstance(entry, dict):
            continue
        partner = entry.get("mirror")
        if not partner:
            continue
        if partner not in signs:
            errors.append(f"{name}: mirror partner {partner!r} not found")
            continue
        pair_key = (min(name, partner), max(name, partner))
        if pair_key in checked_mirrors:
            continue
        checked_mirrors.add(pair_key)
        if signs[partner].get("mirror") != name:
            errors.append(f"{name}: mirror partner {partner!r} does not reciprocate mirror")
        if name in masks_16 and partner in masks_16:
            f16 = flip_mask_horizontal(masks_16[name], 16)
            f12 = flip_mask_horizontal(masks_12[name], 12)
            if mask_diff_ratio(f16, masks_16[partner]) > 0.02 or mask_diff_ratio(f12, masks_12[partner]) > 0.02:
                errors.append(
                    f"mirrored pair ({name}, {partner}) does not match under horizontal flip "
                    f"(flipped diff 16px={mask_diff_ratio(f16, masks_16[partner]):.3f}, "
                    f"12px={mask_diff_ratio(f12, masks_12[partner]):.3f})"
                )

    # 4. Pairwise distinctness check at 16 px and 12 px (S6.11: >= 12 %)
    valid_names = [n for n in names if n in masks_16]
    pair_diffs: list[tuple[float, float, float, str, str]] = []
    too_close: list[tuple[float, float, float, str, str]] = []

    for i in range(len(valid_names)):
        na = valid_names[i]
        ma16 = masks_16[na]
        ma12 = masks_12[na]
        for j in range(i + 1, len(valid_names)):
            nb = valid_names[j]
            d16 = mask_diff_ratio(ma16, masks_16[nb])
            d12 = mask_diff_ratio(ma12, masks_12[nb])
            dmin = d16 if d16 < d12 else d12
            rec = (dmin, d16, d12, na, nb)
            pair_diffs.append(rec)
            if d16 < min_diff or d12 < min_diff:
                too_close.append(rec)

    pair_diffs.sort(key=lambda r: (r[0], r[1], r[2], r[3], r[4]))
    closest_ten = pair_diffs[:10]

    for dmin, d16, d12, na, nb in sorted(too_close):
        errors.append(
            f"too alike: {na} vs {nb} (16px={d16 * 100:.1f}%, 12px={d12 * 100:.1f}%, min={min_diff * 100:.0f}%)"
        )

    return {
        "ok": len(errors) == 0,
        "errors": errors,
        "closest": closest_ten,
        "sign_count": len(signs),
    }


def _strip_ink_for_s68(strokes: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Strip ink & optional pen overrides to compare pure mathematical geometry (S6.8)."""
    out = []
    for st in strokes:
        out.append({k: v for k, v in st.items() if k not in ("ink", "pen")})
    return out


def check_glyph_geometry_parity(loaded_files: list[tuple[str, dict[str, Any]]]) -> list[str]:
    """Verify S6.8: all kind=='glyph' signs share identical geometry across families."""
    if len(loaded_files) < 2:
        return []
    errors: list[str] = []
    base_label, base_data = loaded_files[0]
    base_signs = base_data.get("signs", {})
    glyph_keys = sorted(k for k, v in base_signs.items() if isinstance(v, dict) and v.get("kind") == "glyph")
    for label, data in loaded_files[1:]:
        other_signs = data.get("signs", {})
        for gk in glyph_keys:
            if gk not in other_signs:
                errors.append(f"S6.8 glyph {gk} missing in {label}")
                continue
            for lod in ("full", "simple"):
                g0 = _strip_ink_for_s68(base_signs[gk][lod])
                g1 = _strip_ink_for_s68(other_signs[gk][lod])
                if g0 != g1:
                    errors.append(f"S6.8 glyph {gk}.{lod} geometry differs between {base_label} and {label}")
    return errors


def load_required_meanings(icons_path: Path | None, commands_path: Path | None) -> set[str] | None:
    if icons_path is None:
        return None
    with icons_path.open("r", encoding="utf-8") as f:
        meanings = set(json.load(f)["icons"].keys())
    if commands_path is not None and commands_path.exists():
        with commands_path.open("r", encoding="utf-8") as f:
            cmd = json.load(f)
        meanings |= set(cmd.get("icons", {}).values())
        meanings |= set(cmd.get("arguments", {}).values())
    return meanings


def load(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as f:
        return json.load(f)


def whole(styles: Path, style: str, seen: tuple[str, ...] = ()) -> dict[str, Any]:
    """The signs of a style with what it takes from those that it falls back to, as the window puts them together."""
    path = styles / style / "icons.json"
    own = load(path) if path.is_file() else {}
    if style in {family["id"] for family in build_signs.FAMILIES}:
        return own
    if style in seen:
        raise ValueError(f"the fallback of {style} goes in a circle")
    base = whole(styles, load(styles / style / "style.json").get("fallback", "plain"), (*seen, style))
    for grid in ("grid", "simpleGrid"):
        if own.get(grid, base[grid]) != base[grid]:
            raise ValueError(f"{style} has a {grid} of its own, which this check cannot lay over that of its family")
    return {**base, **own, "signs": {**base["signs"], **own.get("signs", {})}}


def differs_from_scripts(styles: Path) -> list[str]:
    """The families whose file is not what the scripts make."""
    return [family["id"] for family in build_signs.FAMILIES
            if (styles / family["id"] / "icons.json").read_bytes() != build_signs.text_of(family).encode("utf-8")]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Check the signs of every style.")
    parser.add_argument("--design", type=Path, default=DESIGN, help="the design folder, with icons.json, command-icons.json and styles/")
    design = parser.parse_args(argv).design
    styles, required = design / "styles", load_required_meanings(design / "icons.json", design / "command-icons.json")
    all_ok, loaded = True, []
    for style in sorted(path.parent.name for path in styles.glob("*/icons.json")):
        data = whole(styles, style)
        loaded.append((style, data))
        report = check_file(data, required_meanings=required)
        print(f"{style}: {report['sign_count']} signs, " + ("good" if report["ok"] else f"{len(report['errors'])} faults"))
        for _, d16, d12, na, nb in report["closest"][:3]:
            print(f"  closest: {na} and {nb}, {d16:.1%} at 16 px, {d12:.1%} at 12 px")
        for error in report["errors"]:
            all_ok = False
            print(f"  - {error}")
    problems = check_glyph_geometry_parity(loaded)
    problems += [f"{style}/icons.json is not what tools/design/signs/build_signs.py makes" for style in differs_from_scripts(styles)]
    for problem in problems:
        all_ok = False
        print(f"- {problem}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
