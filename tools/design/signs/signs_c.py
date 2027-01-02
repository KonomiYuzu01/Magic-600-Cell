"""Sign definitions part C: marks, provenance, editor, console, follow, mount,
cap, kind, motion, readout, gesture, tools, sound, and general chrome.
"""

from __future__ import annotations

from typing import Callable
from sign_lib import (
    Stroke, arc, circle, dot, hatch_lines, poly, rect, seg, wash_poly, wash_rect,
)

Builder = Callable[[str], tuple[list[Stroke], list[Stroke]]]
Entry = tuple[str | None, str | None, Builder]


def get_signs_c() -> dict[str, Entry]:
    S: dict[str, Entry] = {}

    def reg(name: str, kind: str | None = None, mirror: str | None = None):
        def deco(fn: Builder) -> Builder:
            S[name] = (kind, mirror, fn)
            return fn
        return deco

    # =========================================================================
    # MARKS
    # =========================================================================

    @reg("mark.committed")
    def _(st: str):
        # Solid anchored diamond-core square with double tick anchor
        full = (
            rect(4, 4, 20, 20, ink="ink", style=st)
            + poly([(8.5, 8.5), (15.5, 8.5), (15.5, 15.5), (8.5, 15.5)], ink="part", filled=True)
        )
        simple = (
            rect(3, 3, 13, 13, ink="ink", style=st, simple=True)
            + poly([(6, 6), (10, 6), (10, 10), (6, 10)], ink="part", filled=True, simple=True)
        )
        return full, simple

    @reg("mark.link")
    def _(st: str):
        # Two clearly separated interlocking chain links bridged by a central link bar
        full = (
            poly([(9.5, 7.5), (6.5, 7.5)], ink="ink")
            + [arc(6.5, 12, 4.5, 90, 270, ink="ink")]
            + seg(6.5, 16.5, 9.5, 16.5, ink="ink")
            + seg(14.5, 7.5, 17.5, 7.5, ink="ink")
            + [arc(17.5, 12, 4.5, -90, 90, ink="ink")]
            + seg(17.5, 16.5, 14.5, 16.5, ink="ink")
            + seg(8, 12, 16, 12, ink="part")
        )
        simple = (
            poly([(6, 4), (3, 4), (1, 6), (1, 10), (3, 12), (6, 12)], ink="ink", simple=True)
            + poly([(10, 4), (13, 4), (15, 6), (15, 10), (13, 12), (10, 12)], ink="ink", simple=True)
            + seg(5, 8, 11, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("mark.jumble")
    def _(st: str):
        # Jumbling: split square sheared out of alignment by a half-twist cut!
        full = (
            hatch_lines([(6, 6, 14.5, 6), (6, 8.5, 14.5, 8.5), (9.5, 16, 18, 16)], st)
            + poly([(4, 3.5), (16.5, 3.5), (16.5, 11), (4, 11)], ink="ink", closed=True)
            + poly([(7.5, 13.5), (20, 13.5), (20, 20.5), (7.5, 20.5)], ink="ink", closed=True)
            + seg(2.5, 12, 21.5, 12, ink="part")
        )
        simple = (
            poly([(2, 2), (11, 2), (11, 7), (2, 7)], ink="ink", closed=True, simple=True)
            + poly([(5, 9), (14, 9), (14, 14), (5, 14)], ink="ink", closed=True, simple=True)
            + seg(1, 8, 15, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("mark.practice")
    def _(st: str):
        # Conical laboratory flask with neck, collar, and fluid horizon (hatched liquid in paper)
        full = (
            hatch_lines([(7.5, 17, 16.5, 17), (6.5, 18.5, 17.5, 18.5), (5.5, 20, 18.5, 20)], st)
            + seg(8.5, 3, 15.5, 3, ink="ink")
            + poly([(10, 3), (10, 9), (4, 20.5), (20, 20.5), (14, 9), (14, 3)], ink="ink")
            + seg(7, 15.5, 17, 15.5, ink="part")
        )
        simple = (
            seg(6, 2, 10, 2, ink="ink", simple=True)
            + poly([(7, 2), (7, 6), (2, 14), (14, 14), (9, 6), (9, 2)], ink="ink", simple=True)
            + seg(5, 10, 11, 10, ink="part", simple=True)
        )
        return full, simple

    @reg("mark.pending")
    def _(st: str):
        # Hourglass silhouette with top/bottom caps and sand pinch
        full = (
            wash_poly([(8.5, 17), (15.5, 17), (17, 20), (7, 20)], st)
            + seg(5, 3, 19, 3, ink="ink")
            + seg(5, 21, 19, 21, ink="ink")
            + poly([(6.5, 3), (6.5, 7), (12, 12), (17.5, 7), (17.5, 3)], ink="ink")
            + poly([(6.5, 21), (6.5, 17), (12, 12), (17.5, 17), (17.5, 21)], ink="ink")
            + [dot(12, 17.5, 1.5, ink="part")]
        )
        simple = (
            seg(3, 2, 13, 2, ink="ink", simple=True)
            + seg(3, 14, 13, 14, ink="ink", simple=True)
            + poly([(4, 2), (12, 14)], ink="ink", simple=True)
            + poly([(12, 2), (4, 14)], ink="ink", simple=True)
            + [dot(8, 11, 1, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # PROVENANCE (prov.*)
    # =========================================================================

    @reg("prov.default")
    def _(st: str):
        # Single central origin dot with 4 faint diagonal corner pips
        full = (
            [dot(12, 12, 3.5, ink="ink")]
            + seg(4, 4, 6.5, 6.5, ink="second")
            + seg(20, 4, 17.5, 6.5, ink="second")
            + seg(4, 20, 6.5, 17.5, ink="second")
            + seg(20, 20, 17.5, 17.5, ink="second")
        )
        simple = (
            [dot(8, 8, 2.5, ink="ink", simple=True)]
            + [dot(3, 3, 1, ink="second", simple=True), dot(13, 13, 1, ink="second", simple=True)]
        )
        return full, simple

    @reg("prov.theme")
    def _(st: str):
        # Wide flat painter's brush / paint roller (hatched head in paper)
        full = (
            hatch_lines([(7, 4.5, 7, 7.5), (12, 4.5, 12, 7.5), (17, 4.5, 17, 7.5)], st)
            + rect(4, 3, 20, 9, ink="ink", style=st, chamfer=1, radius=1)
            + seg(12, 9, 12, 14.5, ink="second")
            + poly([(10, 14.5), (14, 14.5), (13.5, 21), (10.5, 21)], ink="part", closed=True)
        )
        simple = (
            poly([(2, 2), (14, 2), (14, 6), (2, 6)], ink="ink", closed=True, simple=True)
            + seg(8, 6, 8, 10, ink="second", simple=True)
            + poly([(6, 10), (10, 10), (10, 14), (6, 14)], ink="part", closed=True, simple=True)
        )
        return full, simple

    @reg("prov.session")
    def _(st: str):
        # Live session capsule track with active beacon dot on the right end
        full = (
            [arc(7.5, 12, 4.5, 90, 270, ink="ink")]
            + seg(7.5, 7.5, 16.5, 7.5, ink="ink")
            + [arc(16.5, 12, 4.5, -90, 90, ink="ink")]
            + seg(16.5, 16.5, 7.5, 16.5, ink="ink")
            + [dot(16.5, 12, 2.5, ink="part")]
        )
        simple = (
            [arc(5, 8, 3, 90, 270, ink="ink", simple=True)]
            + seg(5, 5, 11, 5, ink="ink", simple=True)
            + [arc(11, 8, 3, -90, 90, ink="ink", simple=True)]
            + seg(11, 11, 5, 11, ink="ink", simple=True)
            + [dot(11, 8, 2, ink="part", simple=True)]
        )
        return full, simple

    @reg("prov.override")
    def _(st: str):
        # Angled drafting pencil/stylus writing onto a horizontal datum line
        full = (
            poly([(16.5, 3.5), (20.5, 7.5), (9, 19), (4.5, 19.5), (5, 15)], ink="ink", closed=True)
            + seg(14, 6, 18, 10, ink="second")
            + seg(3.5, 21.5, 20.5, 21.5, ink="part")
        )
        simple = (
            poly([(11, 2), (14, 5), (6, 13), (2, 14), (3, 10)], ink="ink", closed=True, simple=True)
            + seg(10, 14, 14, 14, ink="part", simple=True)
        )
        return full, simple

    @reg("prov.script")
    def _(st: str):
        # Pair of angular curly braces { } flanking a vertical bar
        full = (
            poly([(8.5, 3.5), (6, 5), (6, 10), (3.5, 12), (6, 14), (6, 19), (8.5, 20.5)], ink="ink")
            + poly([(15.5, 3.5), (18, 5), (18, 10), (20.5, 12), (18, 14), (18, 19), (15.5, 20.5)], ink="ink")
            + seg(12, 8.5, 12, 15.5, ink="part")
        )
        simple = (
            poly([(6, 2), (4, 3), (4, 7), (2, 8), (4, 9), (4, 13), (6, 14)], ink="ink", simple=True)
            + poly([(10, 2), (12, 3), (12, 7), (14, 8), (12, 9), (12, 13), (10, 14)], ink="ink", simple=True)
            + [dot(8, 8, 1, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # FOLLOW, EDITOR, CONSOLE
    # =========================================================================

    @reg("follow.pause")
    def _(st: str):
        # Two tall bold pause pillars (hatched left pillar in paper)
        full = (
            hatch_lines([(6.5, 7.5, 8.5, 7.5), (6.5, 12, 8.5, 12), (6.5, 16.5, 8.5, 16.5)], st)
            + rect(5, 4, 10, 20, ink="ink", style=st, chamfer=1, radius=1)
            + rect(14, 4, 19, 20, ink="ink", style=st, chamfer=1, radius=1)
        )
        simple = (
            poly([(3, 2), (6, 2), (6, 14), (3, 14)], ink="ink", closed=True, simple=True)
            + poly([(10, 2), (13, 2), (13, 14), (10, 14)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("follow.goto")
    def _(st: str):
        # Diagonal tracking arrow plunging into a target diamond bottom-right
        full = (
            seg(3.5, 3.5, 12.5, 12.5, ink="ink")
            + poly([(12.5, 7.5), (12.5, 12.5), (7.5, 12.5)], ink="ink")
            + poly([(16.5, 11.5), (21.5, 16.5), (16.5, 21.5), (11.5, 16.5)], ink="part", closed=True)
        )
        simple = (
            seg(2, 2, 9, 9, ink="ink", simple=True)
            + poly([(9, 5), (9, 9), (5, 9)], ink="ink", simple=True)
            + poly([(11, 8), (14, 11), (11, 14), (8, 11)], ink="part", closed=True, simple=True)
        )
        return full, simple

    @reg("editor.wrap")
    def _(st: str):
        # Top line, right U-turn wrap loop, returning left with arrow
        full = (
            seg(3, 6, 19, 6, ink="second")
            + seg(3, 11, 16.5, 11, ink="ink")
            + [arc(16.5, 14.5, 3.5, -90, 90, ink="ink")]
            + seg(16.5, 18, 9.5, 18, ink="ink")
            + poly([(12.5, 15.5), (9.5, 18), (12.5, 20.5)], ink="ink")
        )
        simple = (
            seg(2, 3, 13, 3, ink="second", simple=True)
            + poly([(2, 7), (12, 7), (14, 9), (12, 12), (6, 12)], ink="ink", simple=True)
            + poly([(8, 10), (6, 12), (8, 14)], ink="ink", simple=True)
        )
        return full, simple

    @reg("editor.unused")
    def _(st: str):
        # Angled eraser block wiping along a baseline (hatched grip in paper)
        full = (
            hatch_lines([(11.5, 8.5, 15.5, 12.5), (13.5, 6.5, 17.5, 10.5)], st)
            + poly([(13.5, 4.5), (20.5, 11.5), (12.5, 19.5), (6.5, 19.5), (3.5, 16.5)], ink="ink", closed=True)
            + seg(8.5, 9.5, 15.5, 16.5, ink="second")
            + seg(12.5, 19.5, 21, 19.5, ink="part")
        )
        simple = (
            poly([(9, 2), (14, 7), (8, 13), (4, 13), (2, 11)], ink="ink", closed=True, simple=True)
            + seg(8, 13, 14, 13, ink="part", simple=True)
        )
        return full, simple

    @reg("editor.faults")
    def _(st: str):
        # Segmented diagnostic bug/beetle silhouette (hatched carapace in paper)
        full = (
            hatch_lines([(9.5, 10.5, 14.5, 10.5), (9.5, 13.5, 14.5, 13.5), (9.5, 16.5, 14.5, 16.5)], st)
            + poly([(8, 8), (12, 5), (16, 8), (16, 16.5), (12, 20), (8, 16.5)], ink="ink", closed=True)
            + seg(12, 8.5, 12, 19.5, ink="second")
            + seg(4, 10, 8, 10, ink="ink") + seg(16, 10, 20, 10, ink="ink")
            + seg(3, 14, 8, 14, ink="ink") + seg(16, 14, 21, 14, ink="ink")
            + seg(5, 18, 8, 17, ink="second") + seg(19, 18, 16, 17, ink="second")
        )
        simple = (
            poly([(5, 5), (8, 2), (11, 5), (11, 11), (8, 14), (5, 11)], ink="ink", closed=True, simple=True)
            + seg(2, 6, 5, 6, ink="ink", simple=True) + seg(11, 6, 14, 6, ink="ink", simple=True)
            + seg(2, 10, 5, 10, ink="ink", simple=True) + seg(11, 10, 14, 10, ink="ink", simple=True)
        )
        return full, simple

    @reg("console.typed")
    def _(st: str):
        # Vertical input margin bar + bold rightward arrow
        full = (
            seg(3.5, 6, 3.5, 18, ink="part")
            + seg(7, 12, 20, 12, ink="ink")
            + poly([(15, 7), (20, 12), (15, 17)], ink="ink")
        )
        simple = (
            seg(2, 4, 2, 12, ink="part", simple=True)
            + seg(5, 8, 14, 8, ink="ink", simple=True)
            + poly([(10, 4), (14, 8), (10, 12)], ink="ink", simple=True)
        )
        return full, simple

    @reg("console.echo")
    def _(st: str):
        # Down-then-right L-hooked return echo arrow
        full = (
            poly([(5.5, 4.5), (5.5, 14.5), (19.5, 14.5)], ink="ink")
            + poly([(15, 10), (19.5, 14.5), (15, 19)], ink="ink")
        )
        simple = (
            poly([(3, 2), (3, 10), (13, 10)], ink="ink", simple=True)
            + poly([(10, 7), (13, 10), (10, 13)], ink="ink", simple=True)
        )
        return full, simple

    @reg("console.result")
    def _(st: str):
        # Double bold horizontal equals bars with right result dot
        full = (
            seg(3.5, 8.5, 16.5, 8.5, ink="ink")
            + seg(3.5, 15.5, 16.5, 15.5, ink="ink")
            + [dot(20, 12, 2, ink="part")]
        )
        simple = (
            seg(2, 5, 11, 5, ink="ink", simple=True)
            + seg(2, 11, 11, 11, ink="ink", simple=True)
            + [dot(14, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # MOUNT, CAP, KIND
    # =========================================================================

    @reg("kind.view")
    def _(st: str):
        # Open 2x2 tile grid (4 separated squares, no outer frame)
        full = (
            rect(3, 3, 10, 10, ink="ink", style=st, chamfer=1, radius=1)
            + rect(14, 3, 21, 10, ink="ink", style=st, chamfer=1, radius=1)
            + rect(3, 14, 10, 21, ink="ink", style=st, chamfer=1, radius=1)
            + rect(14, 14, 21, 21, ink="part", style=st, chamfer=1, radius=1)
        )
        simple = (
            poly([(2, 2), (6, 2), (6, 6), (2, 6)], ink="ink", closed=True, simple=True)
            + poly([(10, 2), (14, 2), (14, 6), (10, 6)], ink="ink", closed=True, simple=True)
            + poly([(2, 10), (6, 10), (6, 14), (2, 14)], ink="ink", closed=True, simple=True)
            + poly([(10, 10), (14, 10), (14, 14), (10, 14)], ink="part", closed=True, simple=True)
        )
        return full, simple

    @reg("mount.context")
    def _(st: str):
        # Angled pointer arrow with 2 click-burst rays at its top-left tip
        full = (
            poly([(8, 8), (11.5, 20.5), (14, 15.5), (19.5, 13.5)], ink="ink", closed=True)
            + seg(3, 8, 5.5, 8, ink="part")
            + seg(8, 3, 8, 5.5, ink="part")
            + seg(4, 4, 6, 6, ink="part")
        )
        simple = (
            poly([(6, 6), (8, 14), (10, 11), (14, 9)], ink="ink", closed=True, simple=True)
            + seg(2, 6, 4, 6, ink="part", simple=True)
            + seg(6, 2, 6, 4, ink="part", simple=True)
        )
        return full, simple

    @reg("mount.view")
    def _(st: str):
        # Application window with top title bar & 2 window dots (right title-bar hatch in paper)
        full = (
            hatch_lines([(12.5, 5.5, 19.5, 5.5), (12.5, 7, 19.5, 7)], st)
            + rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(2.5, 9, 21.5, 9, ink="ink")
            + [dot(6, 6, 1, ink="part"), dot(9.5, 6, 1, ink="second")]
        )
        simple = (
            rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + seg(1, 6, 15, 6, ink="ink", simple=True)
            + [dot(4, 4, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("mount.overlay")
    def _(st: str):
        # Three stacked floating isometric diamond planes
        full = (
            poly([(12, 3), (21, 7.5), (12, 12), (3, 7.5)], ink="ink", closed=True)
            + poly([(3, 12), (12, 16.5), (21, 12)], ink="second")
            + poly([(3, 16.5), (12, 21), (21, 16.5)], ink="part")
        )
        simple = (
            poly([(8, 2), (14, 5), (8, 8), (2, 5)], ink="ink", closed=True, simple=True)
            + poly([(2, 8), (8, 11), (14, 8)], ink="second", simple=True)
            + poly([(2, 11), (8, 14), (14, 11)], ink="part", simple=True)
        )
        return full, simple

    @reg("cap.view")
    def _(st: str):
        # Top-banner window with bottom T-split (banner <= 22% of window; hatched in paper)
        if st == "paper":
            top_band = hatch_lines([(4.5, 5.5, 19.5, 5.5), (4.5, 7.5, 19.5, 7.5)], st)
        else:
            top_band = poly([(3, 4), (21, 4), (21, 8), (3, 8)], ink="part", filled=True)
        full = (
            top_band
            + rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(2.5, 9, 21.5, 9, ink="ink")
            + seg(12, 9, 12, 20.5, ink="second")
        )
        simple = (
            poly([(2, 3), (14, 3), (14, 5), (2, 5)], ink="part", filled=True, simple=True)
            + rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + seg(1, 6, 15, 6, ink="ink", simple=True)
            + seg(8, 6, 8, 14, ink="second", simple=True)
        )
        return full, simple

    @reg("cap.panel")
    def _(st: str):
        # Frame with a right-side panel sliding open outward with a left/right arrow
        full = (
            rect(2.5, 3.5, 21.5, 20.5, ink="second", style=st)
            + seg(14.5, 3.5, 14.5, 20.5, ink="ink")
            + seg(5.5, 12, 12, 12, ink="part")
            + poly([(8.5, 9), (5.5, 12), (8.5, 15)], ink="part")
        )
        simple = (
            rect(1, 2, 15, 14, ink="second", style=st, simple=True)
            + seg(10, 2, 10, 14, ink="ink", simple=True)
            + poly([(7, 5), (4, 8), (7, 11)], ink="part", simple=True)
        )
        return full, simple

    @reg("cap.canvas")
    def _(st: str):
        # Drafting fountain-pen nib pointing top-left with vent dot and slit (hatched shoulder in paper)
        full = (
            hatch_lines([(12.5, 15, 16, 11.5), (14, 16.5, 17.5, 13)], st)
            + poly([(4, 4), (19, 10), (15.5, 15.5), (10, 19)], ink="ink", closed=True)
            + seg(4, 4, 11.5, 11.5, ink="second")
            + [dot(12, 12, 1.5, ink="part")]
            + seg(15.5, 15.5, 20.5, 20.5, ink="ink")
        )
        simple = (
            poly([(2, 2), (13, 6), (10, 10), (6, 13)], ink="ink", closed=True, simple=True)
            + seg(2, 2, 8, 8, ink="second", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # MOTION, SOUND, READOUT, GESTURE
    # =========================================================================

    @reg("motion.play")
    def _(st: str):
        # Play triangle with 3 trailing horizontal velocity lines (fine hatch in paper)
        full = (
            hatch_lines([(12, 8.5, 12, 15.5), (14.5, 9.5, 14.5, 14.5), (17, 11, 17, 13)], st)
            + poly([(10, 5.5), (21, 12), (10, 18.5)], ink="ink", closed=True)
            + seg(3, 8, 7, 8, ink="part")
            + seg(2, 12, 7, 12, ink="part")
            + seg(3, 16, 7, 16, ink="part")
        )
        simple = (
            poly([(7, 3), (14, 8), (7, 13)], ink="ink", closed=True, simple=True)
            + seg(1, 5, 4, 5, ink="part", simple=True)
            + seg(1, 8, 4, 8, ink="part", simple=True)
            + seg(1, 11, 4, 11, ink="part", simple=True)
        )
        return full, simple

    @reg("motion.reduced")
    def _(st: str):
        # Damped / clamped motion step-wave flattening into a calm horizontal line
        full = (
            seg(2.5, 12, 21.5, 12, ink="second")
            + poly([(3, 12), (6.5, 5.5), (10, 17.5), (13, 10), (15.5, 12), (21, 12)], ink="ink")
            + [dot(20.5, 12, 1.5, ink="part")]
        )
        simple = (
            poly([(1, 8), (4, 3), (7, 13), (10, 8), (14, 8)], ink="ink", simple=True)
            + [dot(14, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("cue.mute")
    def _(st: str):
        # Speaker cone on left + bold diagonal X cross on right
        full = (
            poly([(3, 9), (7, 9), (12, 4.5), (12, 19.5), (7, 15), (3, 15)], ink="ink", closed=True)
            + seg(15.5, 9, 21, 15, ink="part")
            + seg(21, 9, 15.5, 15, ink="part")
        )
        simple = (
            poly([(1, 6), (4, 6), (8, 2), (8, 14), (4, 10), (1, 10)], ink="ink", closed=True, simple=True)
            + seg(11, 5, 15, 11, ink="part", simple=True)
            + seg(15, 5, 11, 11, ink="part", simple=True)
        )
        return full, simple

    @reg("sound")
    def _(st: str):
        # S6.5 tool/state: speaker cone + 2 concentric acoustic wave arcs
        full = (
            poly([(2.5, 9), (6.5, 9), (11.5, 4.5), (11.5, 19.5), (6.5, 15), (2.5, 15)], ink="ink", closed=True)
            + [arc(12, 12, 4.5, -55, 55, ink="part")]
            + [arc(12, 12, 8.5, -60, 60, ink="ink")]
        )
        simple = (
            poly([(1, 6), (4, 6), (7, 3), (7, 13), (4, 10), (1, 10)], ink="ink", closed=True, simple=True)
            + [arc(8, 8, 3, -55, 55, ink="part", simple=True)]
            + [arc(8, 8, 6, -60, 60, ink="ink", simple=True)]
        )
        return full, simple

    @reg("sound.low")
    def _(st: str):
        # S6.5 sound low state: speaker cone + single compact wave arc & soft dot
        full = (
            poly([(3.5, 9), (7.5, 9), (12.5, 4.5), (12.5, 19.5), (7.5, 15), (3.5, 15)], ink="ink", closed=True)
            + [arc(13, 12, 5, -50, 50, ink="part")]
        )
        simple = (
            poly([(2, 6), (5, 6), (8, 3), (8, 13), (5, 10), (2, 10)], ink="ink", closed=True, simple=True)
            + [arc(9, 8, 4, -50, 50, ink="part", simple=True)]
        )
        return full, simple

    @reg("readout.revision")
    def _(st: str):
        # Horizontal commit rail interrupted by central circular revision node
        full = (
            seg(2, 12, 8, 12, ink="ink")
            + seg(16, 12, 22, 12, ink="ink")
            + circle(12, 12, 4, ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            seg(1, 8, 5, 8, ink="ink", simple=True)
            + seg(11, 8, 15, 8, ink="ink", simple=True)
            + circle(8, 8, 3, ink="ink", simple=True)
        )
        return full, simple

    @reg("readout.position")
    def _(st: str):
        # Precision teardrop map pin pointing down with center hole
        full = (
            [arc(12, 9.5, 6.5, 150, 390, ink="ink")]
            + poly([(6.5, 13), (12, 21.5), (17.5, 13)], ink="ink")
            + [dot(12, 9.5, 2, ink="part")]
        )
        simple = (
            [arc(8, 6, 4, 150, 390, ink="ink", simple=True)]
            + poly([(4, 8), (8, 14), (12, 8)], ink="ink", simple=True)
            + [dot(8, 6, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("readout.queue")
    def _(st: str):
        # 3 staggered horizontal queue bars with numbered/indexed left dots (stepped lengths)
        full = (
            [dot(4.5, 6, 1.5, ink="part"), dot(4.5, 12, 1.5, ink="ink"), dot(4.5, 18, 1.5, ink="second")]
            + seg(9, 6, 21, 6, ink="ink")
            + seg(9, 12, 17.5, 12, ink="ink")
            + seg(9, 18, 14, 18, ink="second")
        )
        simple = (
            [dot(3, 3, 1.5, ink="part", simple=True), dot(3, 8, 1.5, ink="ink", simple=True), dot(3, 13, 1.5, ink="second", simple=True)]
            + seg(7, 3, 14, 3, ink="ink", simple=True)
            + seg(7, 8, 12, 8, ink="ink", simple=True)
            + seg(7, 13, 10, 13, ink="second", simple=True)
        )
        return full, simple

    @reg("gesture.drag")
    def _(st: str):
        # Four-way cardinal drag arrows radiating from a central grip dot
        full = (
            seg(12, 3, 12, 21, ink="ink")
            + seg(3, 12, 21, 12, ink="ink")
            + poly([(9.5, 5.5), (12, 3), (14.5, 5.5)], ink="ink")
            + poly([(9.5, 18.5), (12, 21), (14.5, 18.5)], ink="ink")
            + poly([(5.5, 9.5), (3, 12), (5.5, 14.5)], ink="ink")
            + poly([(18.5, 9.5), (21, 12), (18.5, 14.5)], ink="ink")
            + [dot(12, 12, 2, ink="part")]
        )
        simple = (
            seg(8, 2, 8, 14, ink="ink", simple=True)
            + seg(2, 8, 14, 8, ink="ink", simple=True)
            + poly([(6, 4), (8, 2), (10, 4)], ink="ink", simple=True)
            + poly([(6, 12), (8, 14), (10, 12)], ink="ink", simple=True)
            + poly([(4, 6), (2, 8), (4, 10)], ink="ink", simple=True)
            + poly([(12, 6), (14, 8), (12, 10)], ink="ink", simple=True)
        )
        return full, simple

    @reg("gesture.wheel")
    def _(st: str):
        # Vertical scroll-wheel capsule with central roller pill (3 light hatch lines in paper)
        full = (
            hatch_lines([(8.5, 14, 15.5, 14), (8.5, 16.5, 15.5, 16.5), (9.5, 19, 14.5, 19)], st)
            + [arc(12, 8.5, 5.5, 180, 360, ink="ink")]
            + seg(6.5, 8.5, 6.5, 15.5, ink="ink")
            + [arc(12, 15.5, 5.5, 0, 180, ink="ink")]
            + seg(17.5, 15.5, 17.5, 8.5, ink="ink")
            + seg(12, 6.5, 12, 11.5, ink="part")
        )
        simple = (
            [arc(8, 5, 4, 180, 360, ink="ink", simple=True)]
            + seg(4, 5, 4, 11, ink="ink", simple=True)
            + [arc(8, 11, 4, 0, 180, ink="ink", simple=True)]
            + seg(12, 11, 12, 5, ink="ink", simple=True)
            + seg(8, 4, 8, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("gesture.click")
    def _(st: str):
        # Downward stylus tap striking concentric ripple arcs inside [0, 24]
        full = (
            seg(12, 2, 12, 12, ink="ink")
            + poly([(9, 9), (12, 12), (15, 9)], ink="ink")
            + [dot(12, 14.5, 1.5, ink="part")]
            + [arc(12, 14.5, 4.5, 15, 165, ink="second")]
            + [arc(12, 14.5, 7.5, 25, 155, ink="second")]
        )
        simple = (
            seg(8, 1, 8, 8, ink="ink", simple=True)
            + poly([(5, 5), (8, 8), (11, 5)], ink="ink", simple=True)
            + [dot(8, 11, 1.5, ink="part", simple=True)]
            + [arc(8, 11, 4, 15, 165, ink="second", simple=True)]
        )
        return full, simple

    # =========================================================================
    # GENERAL CHROME & UTILITY
    # =========================================================================

    @reg("search")
    def _(st: str):
        # Precision circular magnifier + bold 45 deg handle
        full = (
            circle(10, 10, 6.5, ink="ink")
            + seg(15, 15, 21, 21, ink="ink")
            + [arc(10, 10, 3.5, 200, 260, ink="part")]
        )
        simple = (
            circle(6, 6, 4, ink="ink", simple=True)
            + seg(9, 9, 14, 14, ink="ink", simple=True)
        )
        return full, simple

    @reg("palette.pin")
    def _(st: str):
        # Diagonal precision pushpin pointing down-left
        full = (
            seg(12.5, 4, 20, 11.5, ink="ink")
            + poly([(14, 5.5), (9.5, 10), (7.5, 10), (14, 16.5), (14, 14.5), (18.5, 10)], ink="ink")
            + seg(10.5, 13.5, 4, 20, ink="part")
        )
        simple = (
            seg(8, 2, 14, 8, ink="ink", simple=True)
            + poly([(10, 4), (6, 8), (8, 10), (12, 6)], ink="ink", closed=True, simple=True)
            + seg(7, 9, 2, 14, ink="part", simple=True)
        )
        return full, simple

    @reg("help.keys")
    def _(st: str):
        # Wide keyboard deck with 3-col keycap matrix and bottom spacebar (slim rim wash in paper)
        full = (
            wash_rect(3.5, 6.5, 20.5, 8, st)
            + rect(2, 5.5, 22, 18.5, ink="ink", style=st)
            + seg(5, 9.5, 7, 9.5, ink="second") + seg(9.5, 9.5, 11.5, 9.5, ink="second")
            + seg(14, 9.5, 16, 9.5, ink="second") + seg(18, 9.5, 19.5, 9.5, ink="second")
            + seg(6, 12.5, 8.5, 12.5, ink="second") + seg(11, 12.5, 13.5, 12.5, ink="second")
            + seg(16, 12.5, 18.5, 12.5, ink="second")
            + seg(7.5, 15.5, 16.5, 15.5, ink="part")
        )
        simple = (
            rect(1, 3, 15, 13, ink="ink", style=st, simple=True)
            + [dot(4, 6, 1, ink="second", simple=True), dot(8, 6, 1, ink="second", simple=True), dot(12, 6, 1, ink="second", simple=True)]
            + seg(4, 10, 12, 10, ink="part", simple=True)
        )
        return full, simple

    @reg("labels")
    def _(st: str):
        # Specimen tag angled diagonally with eyelet hole & fine print hatch lines inside tag in paper
        full = (
            hatch_lines([(10, 15, 15, 10), (11.5, 16.5, 16.5, 11.5), (13, 18, 18, 13)], st)
            + poly([(3.5, 3.5), (12, 3.5), (21, 12.5), (12.5, 21), (3.5, 12)], ink="ink", closed=True)
            + [dot(8, 8, 1.5, ink="part")]
            + seg(10.5, 13, 14.5, 9, ink="second")
        )
        simple = (
            poly([(2, 2), (8, 2), (14, 8), (8, 14), (2, 8)], ink="ink", closed=True, simple=True)
            + [dot(5, 5, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("ref.pick")
    def _(st: str):
        # Precision open crosshair: 4 separated cardinal arms around an open center (no ring!)
        full = (
            seg(12, 2, 12, 8.5, ink="ink")
            + seg(12, 15.5, 12, 22, ink="ink")
            + seg(2, 12, 8.5, 12, ink="ink")
            + seg(15.5, 12, 22, 12, ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            seg(8, 1, 8, 5, ink="ink", simple=True)
            + seg(8, 11, 8, 15, ink="ink", simple=True)
            + seg(1, 8, 5, 8, ink="ink", simple=True)
            + seg(11, 8, 15, 8, ink="ink", simple=True)
            + [dot(8, 8, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("tree.leaf")
    def _(st: str):
        # Tree L-branch connector terminating in a leaf dot
        full = (
            poly([(6, 3.5), (6, 15), (16, 15)], ink="second")
            + [dot(17.5, 15, 2.5, ink="ink")]
        )
        simple = (
            poly([(4, 2), (4, 11), (11, 11)], ink="second", simple=True)
            + [dot(12, 11, 2, ink="ink", simple=True)]
        )
        return full, simple

    @reg("bind.key")
    def _(st: str):
        # Four-corner looped binding knot around a central square
        full = (
            poly([(9, 9), (15, 9), (15, 15), (9, 15)], ink="ink", closed=True)
            + circle(6.5, 6.5, 2.5, ink="ink")
            + circle(17.5, 6.5, 2.5, ink="ink")
            + circle(6.5, 17.5, 2.5, ink="ink")
            + circle(17.5, 17.5, 2.5, ink="ink")
        )
        simple = (
            poly([(6, 6), (10, 6), (10, 10), (6, 10)], ink="ink", closed=True, simple=True)
            + [dot(4, 4, 2, ink="part", simple=True), dot(12, 4, 2, ink="part", simple=True)]
            + [dot(4, 12, 2, ink="part", simple=True), dot(12, 12, 2, ink="part", simple=True)]
        )
        return full, simple

    @reg("character.swap")
    def _(st: str):
        # Two diagonal boxes linked by opposing curved swap arcs
        full = (
            rect(3, 3, 10, 10, ink="ink", style=st, chamfer=1, radius=1)
            + rect(14, 14, 21, 21, ink="part", style=st, chamfer=1, radius=1)
            + [arc(14, 10, 5.5, -80, 0, ink="second")]
            + [arc(10, 14, 5.5, 100, 180, ink="second")]
        )
        simple = (
            poly([(2, 2), (7, 2), (7, 7), (2, 7)], ink="ink", closed=True, simple=True)
            + poly([(9, 9), (14, 9), (14, 14), (9, 14)], ink="part", closed=True, simple=True)
            + seg(9, 4, 13, 4, ink="second", simple=True)
            + seg(3, 12, 7, 12, ink="second", simple=True)
        )
        return full, simple

    @reg("problems.last")
    def _(st: str):
        # Jump-to-last-problem: horizontal jump arrow hitting an exclamation pillar on right
        full = (
            seg(3, 12, 13.5, 12, ink="ink")
            + poly([(10, 8.5), (13.5, 12), (10, 15.5)], ink="ink")
            + seg(18.5, 5, 18.5, 13.5, ink="part")
            + [dot(18.5, 17.5, 1.5, ink="part")]
        )
        simple = (
            seg(2, 8, 9, 8, ink="ink", simple=True)
            + poly([(6, 5), (9, 8), (6, 11)], ink="ink", simple=True)
            + seg(13, 3, 13, 9, ink="part", simple=True)
            + [dot(13, 13, 1.5, ink="part", simple=True)]
        )
        return full, simple

    # =========================================================================
    # S6.5 ADDITIONAL TOOLS (filter, turn, layout, help)
    # =========================================================================

    @reg("tool.filter")
    def _(st: str):
        # Precision funnel tapering from wide top mouth to narrow bottom spout (hatched in paper)
        full = (
            hatch_lines([(6, 5.5, 18, 5.5), (7.5, 8, 16.5, 8), (9.5, 10.5, 14.5, 10.5)], st)
            + poly([(3, 3.5), (21, 3.5), (14, 12.5), (14, 20.5), (10, 18.5), (10, 12.5)], ink="ink", closed=True)
        )
        simple = (
            poly([(2, 2), (14, 2), (9, 8), (9, 14), (7, 13), (7, 8)], ink="ink", closed=True, simple=True)
        )
        return full, simple

    @reg("tool.turn")
    def _(st: str):
        # Interactive rotary turn dial: bold curved turn arrow around center pivot knob
        full = (
            [arc(12, 12, 9, 135, 395, ink="ink")]
            + poly([(18, 3.5), (20.5, 7), (16.5, 7.5)], ink="ink")
            + circle(12, 12, 3.5, ink="second")
            + seg(12, 12, 15, 9, ink="part")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            [arc(8, 8, 6, 135, 390, ink="ink", simple=True)]
            + poly([(12, 2), (14, 5), (11, 5)], ink="ink", simple=True)
            + seg(8, 8, 11, 6, ink="part", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("tool.layout")
    def _(st: str):
        # Architectural layout frame with protruding T-rule guides crossing at an asymmetric splitter
        full = (
            hatch_lines([(5.5, 7, 8.5, 7), (5.5, 10, 8.5, 10), (5.5, 12.5, 8.5, 12.5)], st)
            + rect(4, 4, 21.5, 21.5, ink="ink", style=st, chamfer=1.5, radius=1.5)
            + seg(10, 2, 10, 21.5, ink="part")
            + seg(2, 14.5, 21.5, 14.5, ink="part")
            + [dot(10, 14.5, 1.5, ink="ink")]
        )
        simple = (
            rect(3, 3, 15, 15, ink="ink", style=st, simple=True)
            + seg(7, 1, 7, 15, ink="part", simple=True)
            + seg(1, 10, 15, 10, ink="part", simple=True)
        )
        return full, simple

    @reg("tool.help")
    def _(st: str):
        # Precision guide compass rose (4-pointed star + center guide beacon, NO bare '?')
        full = (
            poly([
                (12, 2.5), (14.5, 9.5), (21.5, 12), (14.5, 14.5),
                (12, 21.5), (9.5, 14.5), (2.5, 12), (9.5, 9.5),
            ], ink="ink", closed=True)
            + [dot(12, 12, 2, ink="part")]
        )
        simple = (
            poly([
                (8, 1), (10, 6), (15, 8), (10, 10),
                (8, 15), (6, 10), (1, 8), (6, 6),
            ], ink="ink", closed=True, simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    return S
