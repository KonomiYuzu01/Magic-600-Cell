"""Sign definitions part A: S6.8 mathematical glyphs, S6.7 status signs,
and S6.4 history, library, script, preview, protect commands.
"""

from __future__ import annotations

from typing import Callable
from sign_lib import (
    Stroke, arc, circle, close, dot, fill, hatch_lines, line_to, mirror_h, move, poly,
    rect, reg_poly_pts, seg, wash_poly, wash_rect,
    ground_history, ground_library, ground_preview, ground_protect, ground_script, ground_way,
)

Builder = Callable[[str], tuple[list[Stroke], list[Stroke]]]
Entry = tuple[str | None, str | None, Builder]  # (kind, mirror, builder)


def get_signs_a() -> dict[str, Entry]:
    S: dict[str, Entry] = {}

    def reg(name: str, kind: str | None = None, mirror: str | None = None):
        def deco(fn: Builder) -> Builder:
            S[name] = (kind, mirror, fn)
            return fn
        return deco

    # =========================================================================
    # S6.8 MATHEMATICAL GLYPHS (kind="glyph")
    # Identical geometry across plain, graphite, paper (only family pen/ends/ink change)
    # =========================================================================

    @reg("glyph.cap", "glyph")
    def _(st: str):
        # Pentagon with a horizontal chord slicing off its upper cap
        pent = reg_poly_pts(12, 12.5, 9.5, 5, -90)
        full = (
            poly([pent[0], (16.5, 7.5), (7.5, 7.5)], ink="part", filled=True)
            + poly(pent, ink="second", closed=True)
            + seg(4.5, 7.5, 19.5, 7.5, ink="ink")
            + poly([pent[4], pent[0], pent[1]], ink="ink")
        )
        sp = [(8, 1), (14, 6), (12, 14), (4, 14), (2, 6)]
        simple = (
            poly([(8, 1), (12, 5), (4, 5)], ink="part", filled=True, simple=True)
            + poly(sp, ink="second", closed=True, simple=True)
            + seg(3, 5, 13, 5, ink="ink", simple=True)
        )
        return full, simple

    @reg("glyph.turn", "glyph")
    def _(st: str):
        # 72 deg (1/5 of round, iconic 600-cell order-5 turn) sector + full reference ring + arrow
        full = (
            circle(12, 12, 9, ink="second")
            + seg(12, 12, 12, 3, ink="second")
            + seg(12, 12, 20.5, 9, ink="second")
            + [arc(12, 12, 9, -90, -18, ink="ink")]
            + poly([(19, 6), (20.5, 9), (17.5, 9.5)], ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            circle(8, 8, 6, ink="second", simple=True)
            + seg(8, 8, 8, 2, ink="second", simple=True)
            + seg(8, 8, 14, 6, ink="second", simple=True)
            + [arc(8, 8, 6, -90, -18, ink="ink", simple=True)]
            + poly([(12, 3), (14, 6), (11, 7)], ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.turn.half", "glyph")
    def _(st: str):
        # 180 deg semicircular half-turn across diameter with opposing tips
        full = (
            seg(3, 14, 21, 14, ink="second")
            + [arc(12, 14, 8, 180, 360, ink="ink")]
            + poly([(17.5, 11), (20, 14), (22, 11)], ink="ink")
            + [dot(4, 14, 1.5, ink="part"), dot(12, 14, 1.5, ink="second")]
        )
        simple = (
            seg(2, 10, 14, 10, ink="second", simple=True)
            + [arc(8, 10, 5, 180, 360, ink="ink", simple=True)]
            + poly([(11, 7), (13, 10), (15, 7)], ink="ink", simple=True)
            + [dot(3, 10, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.axis", "glyph")
    def _(st: str):
        # Diagonal rotational axis piercing a center equatorial ring with polar end-ticks
        full = (
            seg(4, 20, 20, 4, ink="ink")
            + seg(2.5, 18.5, 5.5, 21.5, ink="second")
            + seg(18.5, 2.5, 21.5, 5.5, ink="second")
            + circle(12, 12, 5.5, ink="part")
        )
        simple = (
            seg(2, 14, 14, 2, ink="ink", simple=True)
            + seg(1, 13, 3, 15, ink="second", simple=True)
            + seg(13, 1, 15, 3, ink="second", simple=True)
            + circle(8, 8, 4, ink="part", simple=True)
        )
        return full, simple

    @reg("glyph.piece.1", "glyph")
    def _(st: str):
        # 1-sticker cell piece: single upright triangle with 1 central sticker dot
        full = (
            poly([(12, 3), (21, 19.5), (3, 19.5)], ink="ink", closed=True)
            + [dot(12, 14, 2.5, ink="part")]
        )
        simple = (
            poly([(8, 2), (14, 14), (2, 14)], ink="ink", closed=True, simple=True)
            + [dot(8, 10, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.piece.2", "glyph")
    def _(st: str):
        # 2-sticker ridge/face piece: bisected diamond with 2 sticker dots
        full = (
            poly([(12, 2.5), (21.5, 12), (12, 21.5), (2.5, 12)], ink="ink", closed=True)
            + seg(12, 2.5, 12, 21.5, ink="second")
            + [dot(8, 12, 2, ink="part"), dot(16, 12, 2, ink="part")]
        )
        simple = (
            poly([(8, 1), (15, 8), (8, 15), (1, 8)], ink="ink", closed=True, simple=True)
            + seg(8, 2, 8, 14, ink="second", simple=True)
            + [dot(5, 8, 1.5, ink="part", simple=True), dot(11, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.piece.5", "glyph")
    def _(st: str):
        # 5-sticker edge piece: regular pentagon with 5 spokes and 5 vertex dots
        pts = reg_poly_pts(12, 12.5, 9, 5, -90)
        full = poly(pts, ink="ink", closed=True)
        for px, py in pts:
            full += seg(12, 12.5, px, py, ink="second")
            full += [dot(px, py, 1.5, ink="part")]
        spts = [(8, 2), (14, 6), (12, 14), (4, 14), (2, 6)]
        simple = poly(spts, ink="ink", closed=True, simple=True)
        for px, py in spts:
            simple += seg(8, 8, px, py, ink="second", simple=True)
        simple += [dot(8, 8, 1.5, ink="part", simple=True)]
        return full, simple

    @reg("glyph.piece.20", "glyph")
    def _(st: str):
        # 20 stickers: the icosahedron that the twenty cells round a vertex make, seen on one of its faces
        rim = [(12, 2), (20.5, 7), (20.5, 17), (12, 22), (3.5, 17), (3.5, 7)]
        face = [(12, 7), (17, 15.5), (7, 15.5)]
        full = []
        for i, (x, y) in enumerate(face):
            for j in (-1, 0, 1):
                full += seg(x, y, *rim[(2 * i + j) % 6], ink="second", pen=1)
        full += poly(face, ink="part", closed=True) + poly(rim, ink="ink", closed=True)
        s_rim = [(8, 1), (14, 4), (14, 12), (8, 15), (2, 12), (2, 4)]
        s_face = [(8, 4), (12, 11), (4, 11)]
        simple = []
        for i, (x, y) in enumerate(s_face):
            for j in (-1, 1):
                simple += seg(x, y, *s_rim[(2 * i + j) % 6], ink="second", simple=True, pen=0.75)
        simple += poly(s_face, ink="part", closed=True, simple=True) + poly(s_rim, ink="ink", closed=True, simple=True)
        return full, simple

    @reg("glyph.orbit", "glyph")
    def _(st: str):
        # Orbit: ring with 5 evenly placed orbit points on its circumference
        pts = reg_poly_pts(12, 12, 8.5, 5, -90)
        full = circle(12, 12, 8.5, ink="second") + [dot(x, y, 2, ink="ink") for x, y in pts]
        spts = [(8, 2), (14, 6), (12, 13), (4, 13), (2, 6)]
        simple = circle(8, 8, 6, ink="second", simple=True) + [dot(x, y, 1.5, ink="ink", simple=True) for x, y in spts]
        return full, simple

    @reg("glyph.layer", "glyph")
    def _(st: str):
        # Layer: tilted 4D slice parallelogram slab with reference plane & depth ticks
        full = (
            poly([(6, 6), (21, 6), (18, 14), (3, 14)], ink="ink", closed=True)
            + seg(3, 18.5, 18, 18.5, ink="second")
            + seg(6, 14, 6, 18.5, ink="part")
            + seg(15, 14, 15, 18.5, ink="part")
        )
        simple = (
            poly([(4, 3), (15, 3), (12, 9), (1, 9)], ink="ink", closed=True, simple=True)
            + seg(2, 13, 13, 13, ink="second", simple=True)
            + seg(5, 9, 5, 13, ink="part", simple=True)
            + seg(10, 9, 10, 13, ink="part", simple=True)
        )
        return full, simple

    @reg("glyph.target", "glyph")
    def _(st: str):
        # Target: concentric rings with 4 cardinal reticle ticks
        full = (
            circle(12, 12, 8.5, ink="ink")
            + circle(12, 12, 4, ink="second")
            + [dot(12, 12, 1.5, ink="part")]
            + seg(12, 1.5, 12, 5, ink="ink")
            + seg(12, 19, 12, 22.5, ink="ink")
            + seg(1.5, 12, 5, 12, ink="ink")
            + seg(19, 12, 22.5, 12, ink="ink")
        )
        simple = (
            circle(8, 8, 5, ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
            + seg(8, 1, 8, 4, ink="ink", simple=True)
            + seg(8, 12, 8, 15, ink="ink", simple=True)
            + seg(1, 8, 4, 8, ink="ink", simple=True)
            + seg(12, 8, 15, 8, ink="ink", simple=True)
        )
        return full, simple

    @reg("glyph.buffer", "glyph")
    def _(st: str):
        # Buffer: open-top U-cradle pocket holding a single suspended piece dot
        full = (
            poly([(5, 6), (5, 18.5), (19, 18.5), (19, 6)], ink="ink")
            + seg(3, 6, 7, 6, ink="second")
            + seg(17, 6, 21, 6, ink="second")
            + [dot(12, 12.5, 3, ink="part")]
        )
        simple = (
            poly([(3, 4), (3, 13), (13, 13), (13, 4)], ink="ink", simple=True)
            + [dot(8, 8, 2, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.wanted", "glyph")
    def _(st: str):
        # Wanted: vacant open-sided diamond piece slot below, beckoned to by a downward pointer arrow
        full = (
            seg(12, 2, 12, 9.5, ink="ink")
            + poly([(8.5, 6), (12, 9.5), (15.5, 6)], ink="ink")
            + poly([(10, 12), (6.5, 15.5), (10, 19)], ink="part")
            + poly([(14, 12), (17.5, 15.5), (14, 19)], ink="part")
            + [dot(12, 11, 1, ink="second"), dot(12, 20, 1, ink="second")]
        )
        simple = (
            seg(8, 1, 8, 7, ink="ink", simple=True)
            + poly([(5, 4), (8, 7), (11, 4)], ink="ink", simple=True)
            + poly([(6, 9), (4, 11), (6, 13)], ink="part", simple=True)
            + poly([(10, 9), (12, 11), (10, 13)], ink="part", simple=True)
        )
        return full, simple

    @reg("glyph.protected", "glyph")
    def _(st: str):
        # Protected piece: opposing open clamping chevrons < . > around a piece dot
        full = (
            poly([(9, 3.5), (3, 12), (9, 20.5)], ink="ink")
            + poly([(15, 3.5), (21, 12), (15, 20.5)], ink="ink")
            + seg(9, 7, 6.5, 12, ink="second")
            + seg(15, 7, 17.5, 12, ink="second")
            + [dot(12, 12, 3, ink="part")]
        )
        simple = (
            poly([(6, 2), (2, 8), (6, 14)], ink="ink", simple=True)
            + poly([(10, 2), (14, 8), (10, 14)], ink="ink", simple=True)
            + [dot(8, 8, 2, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.floor", "glyph")
    def _(st: str):
        # Floor: horizontal datum baseline with diagonal hatching below & plumb dot above
        full = (
            seg(2.5, 15, 21.5, 15, ink="ink")
            + seg(5, 15, 3, 20.5, ink="second")
            + seg(10, 15, 8, 20.5, ink="second")
            + seg(15, 15, 13, 20.5, ink="second")
            + seg(20, 15, 18, 20.5, ink="second")
            + seg(12, 4, 12, 15, ink="part")
            + [dot(12, 5, 2, ink="ink")]
        )
        simple = (
            seg(1, 10, 15, 10, ink="ink", simple=True)
            + seg(4, 10, 2, 14, ink="second", simple=True)
            + seg(9, 10, 7, 14, ink="second", simple=True)
            + seg(14, 10, 12, 14, ink="second", simple=True)
            + seg(8, 3, 8, 10, ink="part", simple=True)
            + [dot(8, 3, 1.5, ink="ink", simple=True)]
        )
        return full, simple

    @reg("glyph.seam", "glyph")
    def _(st: str):
        # Seam: vertical boundary curve with horizontal cross-stitches bridging both sides
        full = (
            seg(12, 2.5, 12, 21.5, ink="ink")
            + seg(7.5, 6, 16.5, 6, ink="part")
            + seg(7.5, 10, 16.5, 10, ink="part")
            + seg(7.5, 14, 16.5, 14, ink="part")
            + seg(7.5, 18, 16.5, 18, ink="part")
            + seg(4, 4, 4, 20, ink="second")
            + seg(20, 4, 20, 20, ink="second")
        )
        simple = (
            seg(8, 1, 8, 15, ink="ink", simple=True)
            + seg(4, 4, 12, 4, ink="part", simple=True)
            + seg(4, 8, 12, 8, ink="part", simple=True)
            + seg(4, 12, 12, 12, ink="part", simple=True)
        )
        return full, simple

    @reg("glyph.cell", "glyph")
    def _(st: str):
        # Cell: isometric hexagonal polyhedron with 3 internal Y-edges
        pts = reg_poly_pts(12, 12, 9.5, 6, -90)
        full = (
            poly(pts, ink="ink", closed=True)
            + seg(12, 12, pts[1][0], pts[1][1], ink="second")
            + seg(12, 12, pts[3][0], pts[3][1], ink="second")
            + seg(12, 12, pts[5][0], pts[5][1], ink="second")
            + [dot(12, 12, 1.5, ink="part")]
        )
        spts = [(8, 1), (14, 4), (14, 12), (8, 15), (2, 12), (2, 4)]
        simple = (
            poly(spts, ink="ink", closed=True, simple=True)
            + seg(8, 8, 14, 4, ink="second", simple=True)
            + seg(8, 8, 2, 4, ink="second", simple=True)
            + seg(8, 8, 8, 15, ink="second", simple=True)
        )
        return full, simple

    @reg("glyph.grip", "glyph")
    def _(st: str):
        # Grip: 4 segmented radial grip arcs around a center pivot dot
        full = (
            [arc(12, 12, 8.5, 15, 75, ink="ink")]
            + [arc(12, 12, 8.5, 105, 165, ink="ink")]
            + [arc(12, 12, 8.5, 195, 255, ink="ink")]
            + [arc(12, 12, 8.5, 285, 345, ink="ink")]
            + [dot(12, 12, 2.5, ink="part")]
        )
        simple = (
            [arc(8, 8, 6, 15, 75, ink="ink", simple=True)]
            + [arc(8, 8, 6, 105, 165, ink="ink", simple=True)]
            + [arc(8, 8, 6, 195, 255, ink="ink", simple=True)]
            + [arc(8, 8, 6, 285, 345, ink="ink", simple=True)]
            + [dot(8, 8, 2, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.macro", "glyph")
    def _(st: str):
        # Macro: folded signal wire connecting two terminal dots through a central diamond node
        full = (
            [dot(4.5, 6, 2, ink="ink"), dot(19.5, 18, 2, ink="ink")]
            + poly([(6.5, 6), (12, 6), (12, 9)], ink="second")
            + poly([(12, 15), (12, 18), (17.5, 18)], ink="second")
            + poly([(12, 8.5), (15.5, 12), (12, 15.5), (8.5, 12)], ink="part", closed=True)
        )
        simple = (
            [dot(3, 4, 1.5, ink="ink", simple=True), dot(13, 12, 1.5, ink="ink", simple=True)]
            + poly([(4, 4), (8, 4), (8, 12), (12, 12)], ink="second", simple=True)
            + poly([(8, 6), (10, 8), (8, 10), (6, 8)], ink="part", closed=True, simple=True)
        )
        return full, simple

    @reg("glyph.preview", "glyph")
    def _(st: str):
        # Previewed: seen and not yet done, an eye in the frame of the preview
        full = (
            poly([(2.5, 7), (2.5, 2.5), (7, 2.5)], ink="second")
            + poly([(17, 2.5), (21.5, 2.5), (21.5, 7)], ink="second")
            + poly([(21.5, 17), (21.5, 21.5), (17, 21.5)], ink="second")
            + poly([(7, 21.5), (2.5, 21.5), (2.5, 17)], ink="second")
            + [arc(12, 16, 8.5, 208, 332, ink="ink")]
            + [arc(12, 8, 8.5, 28, 152, ink="ink")]
            + [dot(12, 12, 2.5, ink="part")]
        )
        simple = (
            poly([(1, 4), (1, 1), (4, 1)], ink="second", simple=True)
            + poly([(12, 1), (15, 1), (15, 4)], ink="second", simple=True)
            + poly([(15, 12), (15, 15), (12, 15)], ink="second", simple=True)
            + poly([(4, 15), (1, 15), (1, 12)], ink="second", simple=True)
            + [arc(8, 11, 6, 210, 330, ink="ink", simple=True)]
            + [arc(8, 5, 6, 30, 150, ink="ink", simple=True)]
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("glyph.proof", "glyph")
    def _(st: str):
        # Proof: mathematical QED square seal with ribbon tails & inner tick
        full = (
            poly([(5, 3), (19, 3), (19, 16), (5, 16)], ink="ink", closed=True)
            + poly([(8, 16), (8, 21.5), (12, 19), (16, 21.5), (16, 16)], ink="second")
            + poly([(8.5, 9.5), (11, 12), (15.5, 7)], ink="part")
        )
        simple = (
            poly([(3, 2), (13, 2), (13, 11), (3, 11)], ink="ink", closed=True, simple=True)
            + seg(6, 11, 6, 15, ink="second", simple=True)
            + seg(10, 11, 10, 15, ink="second", simple=True)
            + poly([(5, 6), (7, 8), (11, 4)], ink="part", simple=True)
        )
        return full, simple

    # =========================================================================
    # S6.7 STATUS SIGNS (kind="sign")
    # Octagon=error, Triangle=warning, Circle=notice, Tick=done (no shared outline at 12px)
    # =========================================================================

    @reg("severity.error", "sign")
    def _(st: str):
        oct_f = [(7.5, 2), (16.5, 2), (22, 7.5), (22, 16.5), (16.5, 22), (7.5, 22), (2, 16.5), (2, 7.5)]
        full = (
            wash_poly([(8.5, 3.5), (15.5, 3.5), (18, 6), (6, 6)], st)
            + poly(oct_f, ink="ink", closed=True)
            + seg(8.5, 8.5, 15.5, 15.5, ink="ink")
            + seg(15.5, 8.5, 8.5, 15.5, ink="ink")
        )
        oct_s = [(5, 1), (11, 1), (15, 5), (15, 11), (11, 15), (5, 15), (1, 11), (1, 5)]
        simple = (
            poly(oct_s, ink="ink", closed=True, simple=True)
            + seg(5, 5, 11, 11, ink="ink", simple=True)
            + seg(11, 5, 5, 11, ink="ink", simple=True)
        )
        return full, simple

    @reg("severity.warning", "sign")
    def _(st: str):
        tri_f = [(12, 2.5), (22, 20.5), (2, 20.5)]
        full = (
            wash_poly([(6, 17), (18, 17), (20, 20), (4, 20)], st)
            + poly(tri_f, ink="ink", closed=True)
            + seg(12, 8, 12, 14, ink="ink")
            + [dot(12, 17.5, 1.5, ink="ink")]
        )
        simple = (
            poly([(8, 1), (15, 14), (1, 14)], ink="ink", closed=True, simple=True)
            + seg(8, 6, 8, 10, ink="ink", simple=True)
            + [dot(8, 12, 1, ink="ink", simple=True)]
        )
        return full, simple

    @reg("severity.info", "sign")
    def _(st: str):
        # Circle notice with geometric beacon (dot + footed pillar, not a bare letter)
        full = (
            wash_poly([(9, 4), (15, 4), (14, 6), (10, 6)], st)
            + circle(12, 12, 9.5, ink="ink")
            + [dot(12, 7.5, 1.5, ink="ink")]
            + seg(12, 11, 12, 17, ink="ink")
            + seg(9.5, 17, 14.5, 17, ink="second")
        )
        simple = (
            circle(8, 8, 6, ink="ink", simple=True)
            + [dot(8, 5, 1, ink="ink", simple=True)]
            + seg(8, 8, 8, 12, ink="ink", simple=True)
            + seg(6, 12, 10, 12, ink="second", simple=True)
        )
        return full, simple

    @reg("task.ok", "sign")
    def _(st: str):
        # S6.7 done: bold open tick with NO outer circle/polygon
        full = (
            wash_poly([(7, 16), (10, 19), (15, 13), (12, 13)], st)
            + poly([(3, 13), (9, 19), (21, 5)], ink="ink")
            + seg(7, 21.5, 18, 21.5, ink="part")
        )
        simple = (
            poly([(2, 9), (6, 13), (14, 3)], ink="ink", simple=True)
            + seg(5, 15, 12, 15, ink="part", simple=True)
        )
        return full, simple

    # Other task / state indicators (distinct from S6.7!)
    @reg("task.running")
    def _(st: str):
        # 6-ray radial spinner (no closed circle!)
        full = []
        for deg in (0, 60, 120, 180, 240, 300):
            import math
            r0, r1 = 4.5, 9.5
            rad = math.radians(deg)
            ink = "ink" if deg < 180 else "second"
            full += seg(12 + r0 * math.cos(rad), 12 + r0 * math.sin(rad),
                        12 + r1 * math.cos(rad), 12 + r1 * math.sin(rad), ink=ink)
        simple = (
            seg(8, 1, 8, 4, ink="ink", simple=True)
            + seg(8, 12, 8, 15, ink="second", simple=True)
            + seg(2, 5, 5, 6, ink="ink", simple=True)
            + seg(11, 10, 14, 11, ink="second", simple=True)
            + seg(14, 5, 11, 6, ink="ink", simple=True)
            + seg(5, 10, 2, 11, ink="second", simple=True)
        )
        return full, simple

    @reg("task.cancelled")
    def _(st: str):
        # Slashed diamond (distinct from wide image frame state.notdrawn & S6.7 shapes)
        full = (
            wash_poly([(12, 3.5), (17.5, 9), (6.5, 9)], st)
            + poly([(12, 2.5), (21.5, 12), (12, 21.5), (2.5, 12)], ink="second", closed=True)
            + seg(4, 20, 20, 4, ink="ink")
        )
        simple = (
            poly([(8, 1), (15, 8), (8, 15), (1, 8)], ink="second", closed=True, simple=True)
            + seg(2, 14, 14, 2, ink="ink", simple=True)
        )
        return full, simple

    @reg("task.cancel")
    def _(st: str):
        # Stop-frame with solid central stop square
        full = (
            rect(3, 3, 21, 21, ink="second", style=st)
            + poly([(8, 8), (16, 8), (16, 16), (8, 16)], ink="ink", filled=True)
        )
        simple = (
            rect(2, 2, 14, 14, ink="second", style=st, simple=True)
            + poly([(5, 5), (11, 5), (11, 11), (5, 11)], ink="ink", filled=True, simple=True)
        )
        return full, simple

    @reg("state.loading")
    def _(st: str):
        # Open 270 deg sweep arc with leading bead dot
        full = (
            [arc(12, 12, 8.5, -90, 180, ink="ink")]
            + [dot(12, 3.5, 2, ink="part")]
        )
        simple = (
            [arc(8, 8, 6, -90, 180, ink="ink", simple=True)]
            + [dot(8, 2, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("state.notdrawn")
    def _(st: str):
        # Wide picture frame with clear mountain horizon + diagonal strike-through
        full = (
            rect(2, 4.5, 22, 19.5, ink="second", style=st)
            + poly([(4, 17.5), (9, 11.5), (13, 15.5), (17, 10.5), (20, 17.5)], ink="second")
            + [dot(7, 8, 1.5, ink="part")]
            + seg(2, 21, 22, 3, ink="ink")
        )
        simple = (
            rect(1, 3, 15, 13, ink="second", style=st, simple=True)
            + poly([(3, 11), (6, 7), (9, 10), (12, 7), (14, 11)], ink="second", simple=True)
            + seg(1, 14, 15, 2, ink="ink", simple=True)
        )
        return full, simple

    @reg("state.empty")
    def _(st: str):
        # Open-top empty basin/tray with void above
        full = (
            hatch_lines([(6.5, 16.5, 17.5, 16.5), (7, 18.5, 17, 18.5)], st)
            + poly([(3, 11), (5, 20), (19, 20), (21, 11)], ink="ink")
            + seg(4, 14, 9, 14, ink="second")
            + seg(15, 14, 20, 14, ink="second")
            + seg(9, 14, 10.5, 16.5, ink="second")
            + seg(15, 14, 13.5, 16.5, ink="second")
            + seg(10.5, 16.5, 13.5, 16.5, ink="second")
        )
        simple = (
            poly([(2, 7), (3, 14), (13, 14), (14, 7)], ink="ink", simple=True)
            + seg(3, 10, 6, 10, ink="second", simple=True)
            + seg(10, 10, 13, 10, ink="second", simple=True)
            + seg(6, 10, 10, 12, ink="second", simple=True)
        )
        return full, simple

    @reg("state.error")
    def _(st: str):
        # Split fault frame with jagged fracture bolt inside (distinct from octagon severity.error)
        full = (
            poly([(3, 8), (3, 3), (9, 3)], ink="second")
            + poly([(15, 3), (21, 3), (21, 8)], ink="second")
            + poly([(21, 16), (21, 21), (15, 21)], ink="second")
            + poly([(9, 21), (3, 21), (3, 16)], ink="second")
            + poly([(13.5, 4.5), (8.5, 12.5), (14.5, 12.5), (10.5, 19.5)], ink="ink")
        )
        simple = (
            poly([(2, 5), (2, 2), (6, 2)], ink="second", simple=True)
            + poly([(10, 14), (14, 14), (14, 11)], ink="second", simple=True)
            + poly([(10, 2), (5, 8), (11, 8), (6, 14)], ink="ink", simple=True)
        )
        return full, simple

    @reg("state.stale")
    def _(st: str):
        # Broken clock arc + angled hands + bottom-right alert bar
        full = (
            [arc(11.5, 12, 8.5, 55, 355, ink="second")]
            + poly([(11.5, 7), (11.5, 12), (15.5, 14)], ink="ink")
            + seg(20.5, 14.5, 20.5, 19, ink="part")
            + [dot(20.5, 21.5, 1.25, ink="part")]
        )
        simple = (
            [arc(7, 8, 6, 55, 350, ink="second", simple=True)]
            + poly([(7, 4), (7, 8), (10, 10)], ink="ink", simple=True)
            + seg(14, 9, 14, 13, ink="part", simple=True)
            + [dot(14, 15, 1, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # S6.4 HISTORY KIND (kind="history", round ground)
    # =========================================================================

    @reg("panel.history", "history")
    def _(st: str):
        # Time and the way back: a clock whose round is itself the arrow that goes back, in full ink
        full = (
            ground_history(st)
            + [arc(12, 12, 10, 209, 540, ink="ink")]
            + poly([(3, 2), (3, 7.5), (8.5, 7.5)], ink="ink")
            + poly([(12, 6.5), (12, 12.5), (16, 15)], ink="ink")
        )
        simple = (
            ground_history(st, simple=True)
            + [arc(8, 8, 7, 206.5, 540, ink="ink", simple=True)]
            + poly([(2, 1), (2, 5), (6, 5)], ink="ink", simple=True)
            + poly([(8, 4), (8, 8), (11, 10)], ink="ink", simple=True)
        )
        return full, simple

    @reg("history.undo", "history", mirror="history.redo")
    def _(st: str):
        # The way goes back: a strong arrow to the left that comes round from the line it stands on. No ring: at 18 pixels only the ring was seen.
        if st == "graphite":
            turn_f = poly([(3.5, 8), (18, 8), (21, 11), (21, 17), (18, 20), (15, 20)], ink="ink", pen=2)
            turn_s = poly([(2, 6), (12, 6), (14, 8), (14, 12), (12, 14), (10, 14)], ink="ink", simple=True, pen=1.5)
        else:
            turn_f = [move(3.5, 8, pen=2), line_to(15, 8), arc(15, 14, 6, -90, 90)]
            turn_s = [move(2, 6, simple=True, pen=1.5), line_to(10, 6, simple=True), arc(10, 10, 4, -90, 90, simple=True)]
        full = ground_way(st) + turn_f + poly([(8.5, 3), (3.5, 8), (8.5, 13)], ink="ink", pen=2)
        simple = ground_way(st, simple=True) + turn_s + poly([(6, 2), (2, 6), (6, 10)], ink="ink", simple=True, pen=1.5)
        return full, simple

    @reg("history.redo", "history", mirror="history.undo")
    def _(st: str):
        f_u, s_u = S["history.undo"][2](st)
        return mirror_h(f_u, 24), mirror_h(s_u, 16)

    @reg("history.roll", "history")
    def _(st: str):
        # Back to this state: the states on their line, and one leap from the last to an earlier one
        full = (
            ground_way(st)
            + [dot(5.5, 20, 3, ink="part"), dot(13.5, 20, 1.5, ink="second"), dot(21, 20, 1.5, ink="second")]
            + [arc(13.5, 11, 8, 0, -180, ink="ink", pen=2)]
            + poly([(1.5, 9), (5.5, 13), (9.5, 9)], ink="ink", pen=2)
        )
        simple = (
            ground_way(st, simple=True)
            + [dot(4, 13, 2, ink="part", simple=True), dot(9, 14, 1, ink="second", simple=True), dot(14, 14, 1, ink="second", simple=True)]
            + [arc(9, 7, 5, 0, -180, ink="ink", simple=True, pen=1.5)]
            + poly([(1, 5), (4, 8), (7, 5)], ink="ink", simple=True, pen=1.5)
        )
        return full, simple

    @reg("history.partial", "history")
    def _(st: str):
        # Round ground + left stop-wall bar + leftward step arrow stopping against it
        full = (
            ground_history(st)
            + seg(7.5, 7, 7.5, 17, ink="part")
            + seg(16.5, 12, 10, 12, ink="ink")
            + poly([(12.5, 9), (10, 12), (12.5, 15)], ink="ink")
        )
        simple = (
            ground_history(st, simple=True)
            + seg(5, 5, 5, 11, ink="part", simple=True)
            + seg(12, 8, 7, 8, ink="ink", simple=True)
            + poly([(9, 6), (7, 8), (9, 10)], ink="ink", simple=True)
        )
        return full, simple

    @reg("history.branch", "history")
    def _(st: str):
        # Round ground + Y-fork branch with 3 node dots
        full = (
            ground_history(st)
            + seg(8.5, 7, 8.5, 17, ink="ink")
            + poly([(8.5, 14), (14.5, 11.5), (14.5, 8)], ink="ink")
            + [dot(8.5, 7, 1.5, ink="part"), dot(14.5, 8, 1.5, ink="ink"), dot(8.5, 17, 1.5, ink="second")]
        )
        simple = (
            ground_history(st, simple=True)
            + seg(6, 4, 6, 12, ink="ink", simple=True)
            + poly([(6, 10), (11, 7), (11, 5)], ink="ink", simple=True)
            + [dot(11, 5, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("history.copy", "history")
    def _(st: str):
        # Round ground + two staggered overlapping cards inside
        full = (
            ground_history(st)
            + poly([(7, 10), (13.5, 10), (13.5, 17), (7, 17)], ink="ink", closed=True)
            + poly([(10.5, 10), (10.5, 7), (17, 7), (17, 14), (13.5, 14)], ink="second")
        )
        simple = (
            ground_history(st, simple=True)
            + poly([(4, 7), (9, 7), (9, 12), (4, 12)], ink="ink", closed=True, simple=True)
            + poly([(7, 7), (7, 4), (12, 4), (12, 9), (9, 9)], ink="second", simple=True)
        )
        return full, simple

    @reg("history.replay", "history")
    def _(st: str):
        # Round ground + dual opposing loop bars (top right, bottom left)
        full = (
            ground_history(st)
            + poly([(7.5, 10), (16, 10), (14, 7.5)], ink="ink")
            + poly([(16.5, 14), (8, 14), (10, 16.5)], ink="ink")
        )
        simple = (
            ground_history(st, simple=True)
            + poly([(5, 6), (11, 6), (9, 4)], ink="ink", simple=True)
            + poly([(11, 10), (5, 10), (7, 12)], ink="ink", simple=True)
        )
        return full, simple

    @reg("workspace.reset", "history")
    def _(st: str):
        # Round ground + counter-clockwise sweep arrow with crisp arrowhead + center dot
        full = (
            ground_history(st)
            + [arc(12, 12, 5.5, 30, 300, ink="ink")]
            + poly([(11, 4.5), (14.5, 6.5), (11.5, 9)], ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            ground_history(st, simple=True)
            + [arc(8, 8, 4, 30, 290, ink="ink", simple=True)]
            + poly([(7, 2), (10, 4), (7, 6)], ink="ink", simple=True)
            + [dot(8, 8, 1, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # S6.4 LIBRARY KIND (kind="library", box ground)
    # =========================================================================

    @reg("panel.library", "library")
    def _(st: str):
        # Box ground + 3 standing shelves/volumes (right one leaning)
        full = (
            ground_library(st)
            + seg(6.5, 6, 6.5, 18, ink="ink")
            + seg(10.5, 6, 10.5, 18, ink="ink")
            + seg(14.5, 6.5, 17.5, 18, ink="part")
        )
        simple = (
            ground_library(st, simple=True)
            + seg(4, 4, 4, 12, ink="ink", simple=True)
            + seg(8, 4, 8, 12, ink="ink", simple=True)
            + seg(11, 4, 13, 12, ink="part", simple=True)
        )
        return full, simple

    @reg("library.template", "library")
    def _(st: str):
        # Box ground + 2x2 template crosshairs with top-left active quadrant dot
        full = (
            ground_library(st)
            + seg(12, 5, 12, 19, ink="second")
            + seg(5, 12, 19, 12, ink="second")
            + [dot(8.5, 8.5, 2, ink="ink")]
            + [dot(15.5, 15.5, 1.5, ink="part")]
        )
        simple = (
            ground_library(st, simple=True)
            + seg(8, 3, 8, 13, ink="second", simple=True)
            + seg(3, 8, 13, 8, ink="second", simple=True)
            + [dot(5, 5, 1.5, ink="ink", simple=True)]
        )
        return full, simple

    @reg("library.set.query", "library")
    def _(st: str):
        # Box ground + magnifier lens & diagonal handle
        full = (
            ground_library(st)
            + circle(10.5, 10.5, 4.5, ink="ink")
            + seg(14, 14, 18.5, 18.5, ink="ink")
        )
        simple = (
            ground_library(st, simple=True)
            + circle(7, 7, 3, ink="ink", simple=True)
            + seg(9, 9, 13, 13, ink="ink", simple=True)
        )
        return full, simple

    @reg("library.set.piece", "library")
    def _(st: str):
        # Box ground + interlocking L-tetrad piece silhouette inside
        full = (
            ground_library(st)
            + poly([(6.5, 6.5), (12.5, 6.5), (12.5, 11.5), (17.5, 11.5), (17.5, 17.5), (6.5, 17.5)], ink="ink", closed=True)
            + [dot(9.5, 14.5, 1.5, ink="part")]
        )
        simple = (
            ground_library(st, simple=True)
            + poly([(4, 4), (8, 4), (8, 8), (12, 8), (12, 12), (4, 12)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("library.set.position", "library")
    def _(st: str):
        # Box ground + pinpoint diamond marker above a datum line
        full = (
            ground_library(st)
            + poly([(12, 5.5), (16, 10.5), (12, 16), (8, 10.5)], ink="ink", closed=True)
            + [dot(12, 10.5, 1.5, ink="part")]
            + seg(6, 18.5, 18, 18.5, ink="second")
        )
        simple = (
            ground_library(st, simple=True)
            + poly([(8, 3), (11, 7), (8, 11), (5, 7)], ink="ink", closed=True, simple=True)
            + seg(4, 13, 12, 13, ink="second", simple=True)
        )
        return full, simple

    @reg("library.block", "library")
    def _(st: str):
        # Box ground + 4 corner-pinned dashed sub-block brackets inside
        full = (
            ground_library(st)
            + poly([(6.5, 9), (6.5, 6.5), (9, 6.5)], ink="ink")
            + poly([(15, 6.5), (17.5, 6.5), (17.5, 9)], ink="ink")
            + poly([(17.5, 15), (17.5, 17.5), (15, 17.5)], ink="ink")
            + poly([(9, 17.5), (6.5, 17.5), (6.5, 15)], ink="ink")
            + [dot(12, 12, 2, ink="part")]
        )
        simple = (
            ground_library(st, simple=True)
            + seg(4, 4, 6, 4, ink="ink", simple=True) + seg(4, 4, 4, 6, ink="ink", simple=True)
            + seg(10, 4, 12, 4, ink="ink", simple=True) + seg(12, 4, 12, 6, ink="ink", simple=True)
            + seg(4, 12, 6, 12, ink="ink", simple=True) + seg(4, 10, 4, 12, ink="ink", simple=True)
            + seg(10, 12, 12, 12, ink="ink", simple=True) + seg(12, 10, 12, 12, ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("library.state", "library")
    def _(st: str):
        # Box ground + bookmark pennant hanging from top edge
        full = (
            ground_library(st)
            + poly([(8, 2), (8, 18), (12, 14.5), (16, 18), (16, 2)], ink="ink")
        )
        simple = (
            ground_library(st, simple=True)
            + poly([(5, 1), (5, 12), (8, 9), (11, 12), (11, 1)], ink="ink", simple=True)
        )
        return full, simple

    @reg("library.tool", "library")
    def _(st: str):
        # Box ground + diagonal precision wrench with clear open U-jaw at top-right
        full = (
            ground_library(st)
            + seg(6, 18, 13.5, 10.5, ink="ink")
            + [arc(15.5, 8.5, 3, 25, 245, ink="ink")]
            + [dot(6.5, 17.5, 1.25, ink="part")]
        )
        simple = (
            ground_library(st, simple=True)
            + seg(4, 12, 9, 7, ink="ink", simple=True)
            + [arc(11, 5, 2, 20, 250, ink="ink", simple=True)]
        )
        return full, simple

    @reg("package", "library")
    def _(st: str):
        # Box ground + horizontal parcel seal band & vertical top seam
        full = (
            ground_library(st)
            + seg(2, 9, 22, 9, ink="ink")
            + seg(12, 2, 12, 9, ink="ink")
            + seg(9, 14.5, 15, 14.5, ink="part")
        )
        simple = (
            ground_library(st, simple=True)
            + seg(1, 6, 15, 6, ink="ink", simple=True)
            + seg(8, 1, 8, 6, ink="ink", simple=True)
            + seg(6, 10, 10, 10, ink="part", simple=True)
        )
        return full, simple

    @reg("package.install", "library")
    def _(st: str):
        # Box ground + bold downward arrow entering from top rim into bottom tray
        full = (
            ground_library(st)
            + seg(12, 2, 12, 15.5, ink="ink")
            + poly([(7.5, 11), (12, 15.5), (16.5, 11)], ink="ink")
            + poly([(6.5, 17.5), (6.5, 19.5), (17.5, 19.5), (17.5, 17.5)], ink="part")
        )
        simple = (
            ground_library(st, simple=True)
            + seg(8, 1, 8, 11, ink="ink", simple=True)
            + poly([(4, 7), (8, 11), (12, 7)], ink="ink", simple=True)
            + seg(4, 13, 12, 13, ink="part", simple=True)
        )
        return full, simple

    # =========================================================================
    # S6.4 SCRIPT KIND (kind="script", dog-eared sheet ground)
    # =========================================================================

    @reg("panel.scripts", "script")
    def _(st: str):
        # Sheet ground + 3 indented script lines
        full = (
            ground_script(st)
            + seg(7, 9.5, 13.5, 9.5, ink="ink")
            + seg(9, 13.5, 17, 13.5, ink="ink")
            + seg(7, 17.5, 15, 17.5, ink="second")
        )
        simple = (
            ground_script(st, simple=True)
            + seg(4, 6, 9, 6, ink="ink", simple=True)
            + seg(6, 9, 12, 9, ink="ink", simple=True)
            + seg(4, 12, 10, 12, ink="second", simple=True)
        )
        return full, simple

    @reg("script.run", "script")
    def _(st: str):
        # Sheet ground + right-pointing play triangle
        full = (
            ground_script(st)
            + poly([(8.5, 8.5), (16.5, 13.5), (8.5, 18.5)], ink="ink", closed=True)
        )
        simple = (
            ground_script(st, simple=True)
            + poly([(5, 6), (11, 9), (5, 12)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("script.abort", "script")
    def _(st: str):
        # Sheet ground + bold diagonal cross X inside
        full = (
            ground_script(st)
            + seg(8, 9.5, 16, 17.5, ink="ink")
            + seg(16, 9.5, 8, 17.5, ink="ink")
        )
        simple = (
            ground_script(st, simple=True)
            + seg(5, 6, 11, 12, ink="ink", simple=True)
            + seg(11, 6, 5, 12, ink="ink", simple=True)
        )
        return full, simple

    @reg("script.rerun", "script")
    def _(st: str):
        # Sheet ground + clockwise circular arc arrow with clear head inside
        full = (
            ground_script(st)
            + [arc(12, 14, 4.5, -55, 230, ink="ink")]
            + poly([(13, 8), (15.5, 10.5), (12.5, 11.5)], ink="ink")
        )
        simple = (
            ground_script(st, simple=True)
            + [arc(8, 10, 3, -45, 230, ink="ink", simple=True)]
            + poly([(9, 5), (11, 8), (8, 8)], ink="ink", simple=True)
        )
        return full, simple

    @reg("script.mark", "script")
    def _(st: str):
        # Sheet ground + centered diamond mark inside
        full = (
            ground_script(st)
            + poly([(12, 8.5), (16.5, 13.5), (12, 18.5), (7.5, 13.5)], ink="ink", closed=True)
            + [dot(12, 13.5, 1.5, ink="part")]
        )
        simple = (
            ground_script(st, simple=True)
            + poly([(8, 6), (11, 9), (8, 12), (5, 9)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("scripts.restart", "script")
    def _(st: str):
        # Sheet ground + opposing top/bottom restart arrows
        full = (
            ground_script(st)
            + poly([(7.5, 11), (15.5, 11), (13.5, 9)], ink="ink")
            + poly([(16.5, 16), (8.5, 16), (10.5, 18)], ink="ink")
        )
        simple = (
            ground_script(st, simple=True)
            + poly([(5, 7), (11, 7), (9, 5)], ink="ink", simple=True)
            + poly([(11, 11), (5, 11), (7, 13)], ink="ink", simple=True)
        )
        return full, simple

    @reg("keymap.export", "script")
    def _(st: str):
        # Sheet ground + bold export arrow piercing out the right edge
        full = (
            ground_script(st)
            + seg(10.5, 13.5, 22, 13.5, ink="ink")
            + poly([(18.5, 10), (22, 13.5), (18.5, 17)], ink="ink")
        )
        simple = (
            ground_script(st, simple=True)
            + seg(7, 9, 15, 9, ink="ink", simple=True)
            + poly([(12, 6), (15, 9), (12, 12)], ink="ink", simple=True)
        )
        return full, simple

    @reg("keymap.defaults")
    def _(st: str):
        # The keys as they came: the keyboard, and over it the way back
        full = (
            rect(2, 11.5, 22, 21.5, ink="ink", style=st)
            + [dot(6.5, 16.5, 1.5, ink="part"), dot(12, 16.5, 1.5, ink="part"), dot(17.5, 16.5, 1.5, ink="part")]
            + poly([(3.5, 5), (17, 5), (19, 7), (19, 8.5)], ink="ink")
            + poly([(7, 1.5), (3.5, 5), (7, 8.5)], ink="ink")
        )
        simple = (
            rect(1, 8, 15, 15, ink="ink", style=st, simple=True)
            + [dot(4, 11, 1, ink="part", simple=True), dot(8, 11, 1, ink="part", simple=True), dot(12, 11, 1, ink="part", simple=True)]
            + poly([(2, 3), (12, 3), (13, 4), (13, 5)], ink="ink", simple=True)
            + poly([(4, 1), (2, 3), (4, 5)], ink="ink", simple=True)
        )
        return full, simple

    @reg("workspace.script", "script")
    def _(st: str):
        # Two strong brackets, and the sheet behind them. Their feet end at one place, whichever way the pen ends.
        foot_f, foot_s = (1, 1) if st == "plain" else (0, 0)
        full = (
            ground_script(st)
            + poly([(9.5 + foot_f, 9), (7.5, 9), (7.5, 18), (9.5 + foot_f, 18)], ink="ink", pen=2.5)
            + poly([(14.5 - foot_f, 9), (16.5, 9), (16.5, 18), (14.5 - foot_f, 18)], ink="ink", pen=2.5)
        )
        simple = (
            ground_script(st, simple=True)
            + poly([(6 + foot_s, 6), (5, 6), (5, 12), (6 + foot_s, 12)], ink="ink", simple=True, pen=2)
            + poly([(10 - foot_s, 6), (11, 6), (11, 12), (10 - foot_s, 12)], ink="ink", simple=True, pen=2)
        )
        return full, simple

    # =========================================================================
    # S6.4 PREVIEW KIND (kind="preview", four-corner frame ground)
    # =========================================================================

    @reg("preview.commit", "preview")
    def _(st: str):
        # Corner-frame ground + crisp check mark inside
        full = (
            ground_preview(st)
            + poly([(6.5, 12.5), (10.5, 16.5), (17.5, 7.5)], ink="ink")
        )
        simple = (
            ground_preview(st, simple=True)
            + poly([(4, 8), (7, 11), (12, 5)], ink="ink", simple=True)
        )
        return full, simple

    @reg("preview.discard", "preview")
    def _(st: str):
        # Corner-frame ground + open bin vessel with lid bar inside
        full = (
            ground_preview(st)
            + seg(7, 8, 17, 8, ink="ink")
            + seg(10, 6, 14, 6, ink="second")
            + poly([(8, 8), (9, 18), (15, 18), (16, 8)], ink="ink")
            + seg(12, 10.5, 12, 15.5, ink="second")
        )
        simple = (
            ground_preview(st, simple=True)
            + seg(4, 5, 12, 5, ink="ink", simple=True)
            + poly([(5, 5), (6, 12), (10, 12), (11, 5)], ink="ink", simple=True)
        )
        return full, simple

    @reg("preview.promote", "preview")
    def _(st: str):
        # Corner-frame ground + upward promotion arrow rising from base
        full = (
            ground_preview(st)
            + seg(12, 17.5, 12, 6.5, ink="ink")
            + poly([(7.5, 11), (12, 6.5), (16.5, 11)], ink="ink")
            + seg(7.5, 18, 16.5, 18, ink="part")
        )
        simple = (
            ground_preview(st, simple=True)
            + seg(8, 12, 8, 4, ink="ink", simple=True)
            + poly([(5, 7), (8, 4), (11, 7)], ink="ink", simple=True)
        )
        return full, simple

    @reg("preview.moves", "preview")
    def _(st: str):
        # Corner-frame ground + 3 stepped/staggered move bars (staircase lengths)
        full = (
            ground_preview(st)
            + [dot(6.5, 7.5, 1.25, ink="part"), dot(6.5, 12, 1.25, ink="part"), dot(6.5, 16.5, 1.25, ink="part")]
            + seg(9.5, 7.5, 14, 7.5, ink="ink")
            + seg(9.5, 12, 17.5, 12, ink="ink")
            + seg(9.5, 16.5, 15.5, 16.5, ink="second")
        )
        simple = (
            ground_preview(st, simple=True)
            + seg(4, 5, 9, 5, ink="ink", simple=True)
            + seg(4, 8, 12, 8, ink="ink", simple=True)
            + seg(4, 11, 10, 11, ink="part", simple=True)
        )
        return full, simple

    @reg("cap.preview", "preview")
    def _(st: str):
        # Corner-frame ground + right-pointing play triangle inside
        full = (
            ground_preview(st)
            + poly([(8.5, 7), (17, 12), (8.5, 17)], ink="ink", closed=True)
        )
        simple = (
            ground_preview(st, simple=True)
            + poly([(5, 4), (12, 8), (5, 12)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("mark.autoframe", "preview")
    def _(st: str):
        # Corner-frame ground + bold inner crosshair + centered target dot
        full = (
            ground_preview(st)
            + seg(12, 5.5, 12, 18.5, ink="ink")
            + seg(5.5, 12, 18.5, 12, ink="ink")
            + [dot(12, 12, 2.5, ink="part")]
        )
        simple = (
            ground_preview(st, simple=True)
            + seg(8, 3, 8, 13, ink="ink", simple=True)
            + seg(3, 8, 13, 8, ink="ink", simple=True)
            + [dot(8, 8, 2, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # S6.4 PROTECT KIND (kind="protect", shield outline ground)
    # =========================================================================

    @reg("lock", "protect")
    def _(st: str):
        # Shield ground + closed shackle padlock body with keyhole dot
        full = (
            ground_protect(st)
            + [arc(12, 9.5, 3, 180, 360, ink="ink")]
            + seg(9, 9.5, 9, 11.5, ink="ink")
            + seg(15, 9.5, 15, 11.5, ink="ink")
            + poly([(7.5, 11.5), (16.5, 11.5), (16.5, 16.5), (7.5, 16.5)], ink="ink", closed=True)
            + [dot(12, 14, 1.25, ink="part")]
        )
        simple = (
            ground_protect(st, simple=True)
            + [arc(8, 6, 2, 180, 360, ink="ink", simple=True)]
            + poly([(5, 7), (11, 7), (11, 11), (5, 11)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("mark.protected", "protect")
    def _(st: str):
        # "this piece is held by a closed layer": piece diamond held inside the closed shield
        full = (
            ground_protect(st)
            + poly([(12, 6.5), (16, 11), (12, 15.5), (8, 11)], ink="ink", closed=True)
            + seg(4, 11, 8, 11, ink="part")
            + seg(16, 11, 20, 11, ink="part")
            + [dot(12, 11, 1.5, ink="part")]
        )
        simple = (
            ground_protect(st, simple=True)
            + poly([(8, 4), (11, 7), (8, 10), (5, 7)], ink="ink", closed=True, simple=True)
            + seg(2, 7, 5, 7, ink="part", simple=True)
            + seg(11, 7, 14, 7, ink="part", simple=True)
        )
        return full, simple

    @reg("scripts.safe", "protect")
    def _(st: str):
        # Shield ground + clean inner check tick
        full = (
            ground_protect(st)
            + poly([(7.5, 11.5), (10.5, 14.5), (16.5, 8)], ink="ink")
        )
        simple = (
            ground_protect(st, simple=True)
            + poly([(5, 7), (7, 10), (11, 5)], ink="ink", simple=True)
        )
        return full, simple

    @reg("package.revoke", "protect")
    def _(st: str):
        # Shield ground + diagonal cross X inside
        full = (
            ground_protect(st)
            + seg(8, 7.5, 16, 15.5, ink="ink")
            + seg(16, 7.5, 8, 15.5, ink="ink")
        )
        simple = (
            ground_protect(st, simple=True)
            + seg(5, 4, 11, 10, ink="ink", simple=True)
            + seg(11, 4, 5, 10, ink="ink", simple=True)
        )
        return full, simple

    return S
