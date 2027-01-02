"""Sign definitions part B: S6.4 look kind, panels, pairs, workspaces, navigation."""

from __future__ import annotations

from typing import Callable
from sign_lib import (
    Stroke, arc, circle, close, dot, fill, hatch_lines, line_to, mirror_h, move, poly,
    rect, seg, wash_poly, wash_rect, ground_look,
)

Builder = Callable[[str], tuple[list[Stroke], list[Stroke]]]
Entry = tuple[str | None, str | None, Builder]


def get_signs_b() -> dict[str, Entry]:
    S: dict[str, Entry] = {}

    def reg(name: str, kind: str | None = None, mirror: str | None = None):
        def deco(fn: Builder) -> Builder:
            S[name] = (kind, mirror, fn)
            return fn
        return deco

    # =========================================================================
    # S6.4 LOOK KIND (kind="look", eye-field ground)
    # =========================================================================

    @reg("tool.look", "look")
    def _(st: str):
        # Eye field + concentric iris & pupil dot
        full = (
            ground_look(st)
            + circle(12, 12, 4, ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            ground_look(st, simple=True)
            + circle(8, 8, 3, ink="ink", simple=True)
            + [dot(8, 8, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("kind.read", "look")
    def _(st: str):
        # Eye field + horizontal scan line + off-center focus dot
        full = (
            ground_look(st)
            + seg(5.5, 12, 18.5, 12, ink="ink")
            + [dot(12, 12, 2.5, ink="part")]
        )
        simple = (
            ground_look(st, simple=True)
            + seg(4, 8, 12, 8, ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("cap.read", "look")
    def _(st: str):
        # Eye field + clean outer vertical scan gate brackets flanking the eye
        full = (
            ground_look(st)
            + poly([(6.5, 3), (3, 3), (3, 21), (6.5, 21)], ink="ink")
            + poly([(17.5, 3), (21, 3), (21, 21), (17.5, 21)], ink="ink")
            + [dot(12, 12, 2.5, ink="part")]
        )
        simple = (
            ground_look(st, simple=True)
            + poly([(4, 1), (2, 1), (2, 15), (4, 15)], ink="ink", simple=True)
            + poly([(12, 1), (14, 1), (14, 15), (12, 15)], ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("view.reset", "look")
    def _(st: str):
        # Eye field + curved counter-clockwise reset arc sweeping cleanly above the eye
        full = (
            ground_look(st)
            + [arc(12, 11, 8.5, 200, 340, ink="ink")]
            + poly([(3.5, 4.5), (4, 8), (7.5, 7.5)], ink="ink")
            + [dot(12, 12, 2, ink="part")]
        )
        simple = (
            ground_look(st, simple=True)
            + [arc(8, 8, 6, 200, 340, ink="ink", simple=True)]
            + poly([(2, 3), (2, 6), (5, 5)], ink="ink", simple=True)
            + [dot(8, 8, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("view.names")
    def _(st: str):
        # The name of a thing in the view: a plate with a letter, and its point at the thing
        full = (
            [move(2, 2.5), line_to(22, 2.5), line_to(22, 16.5), line_to(10.5, 16.5), line_to(5.5, 21.5), line_to(5.5, 16.5), line_to(2, 16.5), close()]
            + poly([(7.5, 13.5), (12, 5), (16.5, 13.5)], ink="part")
            + seg(9, 11, 15, 11, ink="part")
        )
        simple = (
            [move(1, 1, simple=True), line_to(15, 1, simple=True), line_to(15, 11, simple=True), line_to(7, 11, simple=True), line_to(3, 15, simple=True), line_to(3, 11, simple=True), line_to(1, 11, simple=True), close()]
            + poly([(5, 9), (8, 3), (11, 9)], ink="part", simple=True)
            + seg(6, 7, 10, 7, ink="part", simple=True)
        )
        return full, simple

    @reg("view.findings", "look")
    def _(st: str):
        # Eye field + tall mast rising from eye center to an upper pennant flag
        full = (
            ground_look(st)
            + seg(10, 2.5, 10, 17, ink="ink")
            + poly([(10, 2.5), (19, 6), (10, 9.5)], ink="part", filled=True)
        )
        simple = (
            ground_look(st, simple=True)
            + seg(7, 1, 7, 12, ink="ink", simple=True)
            + poly([(7, 1), (14, 4), (7, 7)], ink="part", filled=True, simple=True)
        )
        return full, simple

    @reg("display.frame", "look")
    def _(st: str):
        # Eye field framed by projecting drafting/crop rails extending past intersections
        full = (
            ground_look(st)
            + seg(2, 4.5, 22, 4.5, ink="ink")
            + seg(2, 19.5, 22, 19.5, ink="ink")
            + seg(4.5, 2, 4.5, 22, ink="ink")
            + seg(19.5, 2, 19.5, 22, ink="ink")
            + [dot(12, 12, 1.5, ink="part")]
        )
        simple = (
            ground_look(st, simple=True)
            + seg(1, 3, 15, 3, ink="ink", simple=True)
            + seg(1, 13, 15, 13, ink="ink", simple=True)
            + seg(3, 1, 3, 15, ink="ink", simple=True)
            + seg(13, 1, 13, 15, ink="ink", simple=True)
        )
        return full, simple

    @reg("display.adaptive", "look")
    def _(st: str):
        # Eye field + rising speedometer needle breaking out toward upper-right dial ticks
        full = (
            ground_look(st)
            + [arc(12, 14.5, 5, 190, 350, ink="second")]
            + seg(12, 14.5, 19, 4.5, ink="ink")
            + [dot(12, 14.5, 2, ink="part")]
            + seg(18.5, 3, 21, 5.5, ink="part")
        )
        simple = (
            ground_look(st, simple=True)
            + seg(8, 10, 14, 2, ink="ink", simple=True)
            + [dot(8, 10, 1.5, ink="part", simple=True)]
            + seg(12, 1, 15, 4, ink="part", simple=True)
        )
        return full, simple

    @reg("theme.family", "look")
    def _(st: str):
        # Eye field + dark/light sun-rays top-right & solid half-disc inside
        full = (
            ground_look(st)
            + [arc(12, 12, 4.5, -90, 90, ink="ink"), fill(ink="ink")]
            + circle(12, 12, 4.5, ink="ink")
            + seg(12, 1.5, 12, 3.5, ink="part")
            + seg(18.5, 3, 17, 5, ink="part")
            + seg(5.5, 3, 7, 5, ink="part")
            + seg(12, 20.5, 12, 22.5, ink="second")
        )
        simple = (
            ground_look(st, simple=True)
            + [arc(8, 8, 3, -90, 90, ink="ink", simple=True), fill(ink="ink")]
            + seg(8, 1, 8, 2, ink="part", simple=True)
            + seg(13, 2, 12, 3, ink="part", simple=True)
            + seg(3, 2, 4, 3, ink="part", simple=True)
            + seg(8, 14, 8, 15, ink="second", simple=True)
        )
        return full, simple

    @reg("contrast.high", "look")
    def _(st: str):
        # Eye field + full left-half filled contrast wedge inside eye
        full = (
            ground_look(st)
            + poly([(4, 12), (12, 6), (12, 18)], ink="ink", filled=True)
            + seg(12, 6, 12, 18, ink="ink")
        )
        simple = (
            ground_look(st, simple=True)
            + poly([(2, 8), (8, 4), (8, 12)], ink="ink", filled=True, simple=True)
        )
        return full, simple

    @reg("preset.next")
    def _(st: str):
        # The funnel of a filter, and the arrow to the next one
        full = (
            poly([(2, 3.5), (17, 3.5), (11.5, 11), (11.5, 18.5), (7.5, 16.5), (7.5, 11)], ink="ink", closed=True)
            + seg(14.5, 17.5, 22, 17.5, ink="ink")
            + poly([(18.5, 13.5), (22.5, 17.5), (18.5, 21.5)], ink="ink")
        )
        simple = (
            poly([(1, 2), (11, 2), (7, 7), (7, 13), (5, 11), (5, 7)], ink="ink", closed=True, simple=True)
            + seg(9, 12, 15, 12, ink="ink", simple=True)
            + poly([(12, 9), (15, 12), (12, 15)], ink="ink", simple=True)
        )
        return full, simple

    @reg("panel.appearance")
    def _(st: str):
        # The looks of the program: a palette with its colours
        full = (
            [arc(12, 12, 9.5, 90, 360), arc(17.5, 12, 4, 0, 90), line_to(15.5, 16), arc(15.5, 18.5, 2.5, 270, 180), close()]
            + [dot(6.5, 13, 1.5, ink="part"), dot(8, 7.5, 1.5, ink="part"), dot(13, 6, 1.5, ink="part"), dot(17.5, 9.5, 1.5, ink="part")]
        )
        simple = (
            [arc(8, 8, 7, 90, 360, simple=True), arc(12, 8, 3, 0, 90, simple=True), line_to(10, 11, simple=True), arc(10, 13, 2, 270, 180, simple=True), close()]
            + [dot(4, 8, 1, ink="part", simple=True), dot(6, 5, 1, ink="part", simple=True), dot(10, 5, 1, ink="part", simple=True)]
        )
        return full, simple

    # Layer toggles — drawn with a clean layer-plane + distinctive subject so they
    # never collide with each other or with look commands at 12 px!
    @reg("layer.cells", "look")
    def _(st: str):
        # Layer datum + one cell, a tetrahedron with one of its faces in the light
        full = (
            seg(2.5, 20.5, 21.5, 20.5, ink="ground")
            + poly([(12, 2.5), (21, 13), (9.5, 17)], ink="part", filled=True)
            + poly([(12, 2.5), (21, 13), (9.5, 17), (3, 13)], ink="ink", closed=True)
            + seg(12, 2.5, 9.5, 17, ink="ink")
        )
        simple = (
            seg(1, 14, 15, 14, ink="ground", simple=True)
            + poly([(8, 1), (14, 9), (6, 11)], ink="part", filled=True, simple=True)
            + poly([(8, 1), (14, 9), (6, 11), (2, 9)], ink="ink", closed=True, simple=True)
            + seg(8, 1, 6, 11, ink="ink", simple=True)
        )
        return full, simple

    @reg("layer.stickers", "look")
    def _(st: str):
        # Layer datum + tilted sticker square with folded/peeled corner
        full = (
            wash_poly([(13, 4), (19.5, 4), (19.5, 10.5)], st)
            + seg(2.5, 20.5, 21.5, 20.5, ink="ground")
            + poly([(4.5, 4), (13.5, 4), (19.5, 10), (19.5, 17.5), (4.5, 17.5)], ink="ink", closed=True)
            + poly([(13.5, 4), (13.5, 10), (19.5, 10)], ink="part")
        )
        simple = (
            seg(1, 14, 15, 14, ink="ground", simple=True)
            + poly([(3, 2), (9, 2), (13, 6), (13, 12), (3, 12)], ink="ink", closed=True, simple=True)
            + poly([(9, 2), (9, 6), (13, 6)], ink="part", simple=True)
        )
        return full, simple

    @reg("layer.grips", "look")
    def _(st: str):
        # Layer datum + 3x2 tactile grip dot array
        full = (
            seg(2.5, 20.5, 21.5, 20.5, ink="ground")
            + [dot(6, 7, 1.5, ink="ink"), dot(12, 7, 1.5, ink="ink"), dot(18, 7, 1.5, ink="ink")]
            + [dot(6, 14, 1.5, ink="part"), dot(12, 14, 1.5, ink="ink"), dot(18, 14, 1.5, ink="part")]
        )
        simple = (
            seg(1, 14, 15, 14, ink="ground", simple=True)
            + [dot(4, 4, 1.5, ink="ink", simple=True), dot(12, 4, 1.5, ink="ink", simple=True)]
            + [dot(4, 10, 1.5, ink="part", simple=True), dot(12, 10, 1.5, ink="ink", simple=True)]
            + [dot(8, 7, 1.5, ink="ink", simple=True)]
        )
        return full, simple

    @reg("layer.axes", "look")
    def _(st: str):
        # Layer datum + 3D Y-axis triad from origin
        full = (
            seg(2.5, 20.5, 21.5, 20.5, ink="ground")
            + seg(12, 13, 12, 3.5, ink="ink")
            + seg(12, 13, 4.5, 17.5, ink="ink")
            + seg(12, 13, 19.5, 17.5, ink="ink")
            + [dot(12, 3.5, 1.5, ink="part"), dot(4.5, 17.5, 1.5, ink="second"), dot(19.5, 17.5, 1.5, ink="second")]
        )
        simple = (
            seg(1, 14, 15, 14, ink="ground", simple=True)
            + seg(8, 9, 8, 2, ink="ink", simple=True)
            + seg(8, 9, 3, 12, ink="ink", simple=True)
            + seg(8, 9, 13, 12, ink="ink", simple=True)
            + [dot(8, 2, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("layer.orbit", "look")
    def _(st: str):
        # Layer datum + circular orbit ring with 2 diagonal opposing satellites
        full = (
            seg(2.5, 20.5, 21.5, 20.5, ink="ground")
            + circle(12, 10.5, 6.5, ink="ink")
            + [dot(7.5, 6, 2, ink="part"), dot(16.5, 15, 2, ink="part")]
            + [dot(12, 10.5, 1.5, ink="second")]
        )
        simple = (
            seg(1, 14, 15, 14, ink="ground", simple=True)
            + circle(8, 7, 5, ink="ink", simple=True)
            + [dot(4, 4, 1.5, ink="part", simple=True), dot(12, 10, 1.5, ink="part", simple=True)]
        )
        return full, simple

    @reg("layer.cycle", "look")
    def _(st: str):
        # Eye field with bold diagonal strike-through slash (cycle/hide visibility)
        full = (
            ground_look(st)
            + circle(12, 12, 3.5, ink="second")
            + seg(3.5, 20.5, 20.5, 3.5, ink="ink")
        )
        simple = (
            ground_look(st, simple=True)
            + seg(2, 14, 14, 2, ink="ink", simple=True)
        )
        return full, simple

    # =========================================================================
    # NAVIGATION & FOLDING (crisp directional chrome, no heavy frame)
    # =========================================================================

    @reg("step.back", None, mirror="step.forward")
    def _(st: str):
        full = (
            poly([(15.5, 4.5), (8, 12), (15.5, 19.5)], ink="ink")
            + seg(18.5, 12, 15, 12, ink="part")
        )
        simple = (
            poly([(11, 2), (5, 8), (11, 14)], ink="ink", simple=True)
            + seg(13, 8, 10, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("step.forward", None, mirror="step.back")
    def _(st: str):
        f_b, s_b = S["step.back"][2](st)
        return mirror_h(f_b, 24), mirror_h(s_b, 16)

    @reg("fold.open")
    def _(st: str):
        full = (
            poly([(4.5, 7.5), (12, 15), (19.5, 7.5)], ink="ink")
            + seg(6, 19, 18, 19, ink="second")
        )
        simple = (
            poly([(2, 4), (8, 10), (14, 4)], ink="ink", simple=True)
            + seg(4, 13, 12, 13, ink="second", simple=True)
        )
        return full, simple

    @reg("fold.closed")
    def _(st: str):
        full = (
            poly([(5, 5.5), (11.5, 12), (5, 18.5)], ink="ink")
            + poly([(12.5, 5.5), (19, 12), (12.5, 18.5)], ink="ink")
        )
        simple = (
            poly([(2, 3), (7, 8), (2, 13)], ink="ink", simple=True)
            + poly([(8, 3), (13, 8), (8, 13)], ink="ink", simple=True)
        )
        return full, simple

    @reg("pane.close")
    def _(st: str):
        full = seg(4.5, 4.5, 19.5, 19.5, ink="ink") + seg(19.5, 4.5, 4.5, 19.5, ink="ink")
        simple = seg(3, 3, 13, 13, ink="ink", simple=True) + seg(13, 3, 3, 13, ink="ink", simple=True)
        return full, simple

    # =========================================================================
    # PANELS, PAIRS, CHROME LAYOUTS
    # =========================================================================

    @reg("panel.tokens")
    def _(st: str):
        # Fanned swatch deck: 3 overlapping angled cards pivoting bottom-left
        full = (
            hatch_lines([(5.5, 7, 9.5, 7), (5.5, 10, 9.5, 10), (5.5, 13, 9.5, 13)], st)
            + rect(4, 3.5, 11, 20.5, ink="ink", style=st, chamfer=1.5, radius=1.5)
            + poly([(11, 6.5), (16.5, 5), (19.5, 17), (11, 19.5)], ink="second")
            + seg(11, 19.5, 21.5, 19.5, ink="part")
            + [dot(7.5, 17, 1.5, ink="part")]
        )
        simple = (
            poly([(2, 2), (8, 2), (8, 14), (2, 14)], ink="ink", closed=True, simple=True)
            + poly([(8, 5), (13, 4), (14, 13), (8, 14)], ink="second", simple=True)
            + [dot(5, 11, 1, ink="part", simple=True)]
        )
        return full, simple

    @reg("panel.inspector")
    def _(st: str):
        # Precision inspection loupe reading a 3-line specimen card (no letter 'i'!)
        full = (
            hatch_lines([(4.5, 5.5, 13.5, 5.5), (4.5, 18.5, 11.5, 18.5)], st)
            + wash_rect(4, 4.5, 14.5, 6.5, st)
            + rect(3, 3.5, 15.5, 20.5, ink="second", style=st)
            + seg(6, 9, 12.5, 9, ink="second")
            + seg(6, 12.5, 10.5, 12.5, ink="second")
            + seg(6, 16, 11.5, 16, ink="second")
            + circle(15, 13.5, 4.5, ink="ink")
            + seg(18.5, 17, 21.5, 20, ink="part")
        )
        simple = (
            poly([(2, 2), (10, 2), (10, 14), (2, 14)], ink="second", closed=True, simple=True)
            + seg(4, 5, 8, 5, ink="second", simple=True)
            + seg(4, 9, 7, 9, ink="second", simple=True)
            + circle(10, 9, 3, ink="ink", simple=True)
            + seg(12, 11, 15, 14, ink="part", simple=True)
        )
        return full, simple

    @reg("panel.tune")
    def _(st: str):
        # 3 horizontal slider tracks with staggered knobs
        full = (
            seg(3, 6, 21, 6, ink="second")
            + [dot(8, 6, 2, ink="ink")]
            + seg(3, 12, 21, 12, ink="second")
            + [dot(16, 12, 2, ink="part")]
            + seg(3, 18, 21, 18, ink="second")
            + [dot(11, 18, 2, ink="ink")]
        )
        simple = (
            seg(2, 3, 14, 3, ink="second", simple=True) + [dot(5, 3, 1.5, ink="ink", simple=True)]
            + seg(2, 8, 14, 8, ink="second", simple=True) + [dot(11, 8, 1.5, ink="part", simple=True)]
            + seg(2, 13, 14, 13, ink="second", simple=True) + [dot(7, 13, 1.5, ink="ink", simple=True)]
        )
        return full, simple

    @reg("panel.tuning")
    def _(st: str):
        # 3 vertical slider tracks with staggered knobs
        full = (
            seg(6, 3, 6, 21, ink="second")
            + [dot(6, 8, 2, ink="ink")]
            + seg(12, 3, 12, 21, ink="second")
            + [dot(12, 16, 2, ink="part")]
            + seg(18, 3, 18, 21, ink="second")
            + [dot(18, 11, 2, ink="ink")]
        )
        simple = (
            seg(3, 2, 3, 14, ink="second", simple=True) + [dot(3, 5, 1.5, ink="ink", simple=True)]
            + seg(8, 2, 8, 14, ink="second", simple=True) + [dot(8, 11, 1.5, ink="part", simple=True)]
            + seg(13, 2, 13, 14, ink="second", simple=True) + [dot(13, 7, 1.5, ink="ink", simple=True)]
        )
        return full, simple

    @reg("panel.problems")
    def _(st: str):
        # A whole warning triangle, and the list that runs down its side
        full = (
            poly([(10, 3.5), (19.5, 20.5), (1.5, 20.5)], ink="ink", closed=True)
            + seg(10, 9.5, 10, 14, ink="ink")
            + [dot(10, 17, 1, ink="ink")]
            + seg(15, 4, 22, 4, ink="part")
            + seg(18, 9.5, 22, 9.5, ink="part")
        )
        simple = (
            poly([(7, 2), (13, 14), (1, 14)], ink="ink", closed=True, simple=True)
            + seg(7, 6, 7, 10, ink="ink", simple=True)
            + [dot(7, 12, 0.5, ink="ink", simple=True)]
            + seg(11, 3, 15, 3, ink="part", simple=True)
            + seg(13, 7, 15, 7, ink="part", simple=True)
        )
        return full, simple

    @reg("panel.console")
    def _(st: str):
        # Terminal frame with prompt chevron > and cursor bar _
        full = (
            wash_rect(4, 4.5, 20, 6.5, st)
            + rect(2.5, 3.5, 21.5, 20.5, ink="second", style=st)
            + poly([(6, 9), (10.5, 12.5), (6, 16)], ink="ink")
            + seg(12.5, 16, 18, 16, ink="part")
        )
        simple = (
            rect(1, 2, 15, 14, ink="second", style=st, simple=True)
            + poly([(4, 5), (7, 8), (4, 11)], ink="ink", simple=True)
            + seg(9, 11, 13, 11, ink="part", simple=True)
        )
        return full, simple

    @reg("panel.tasks")
    def _(st: str):
        # Checklist: 2 small ticks paired with 2 horizontal task bars
        full = (
            poly([(3, 7.5), (5, 9.5), (8.5, 5.5)], ink="part")
            + seg(11, 7.5, 21, 7.5, ink="ink")
            + poly([(3, 16.5), (5, 18.5), (8.5, 14.5)], ink="part")
            + seg(11, 16.5, 21, 16.5, ink="ink")
            + seg(11, 12, 18, 12, ink="second")
        )
        simple = (
            poly([(1, 4), (3, 6), (6, 2)], ink="part", simple=True)
            + seg(8, 4, 15, 4, ink="ink", simple=True)
            + poly([(1, 11), (3, 13), (6, 9)], ink="part", simple=True)
            + seg(8, 11, 15, 11, ink="ink", simple=True)
        )
        return full, simple

    @reg("panel.capmap")
    def _(st: str):
        # Folded 3-panel accordion map with vertical fold creases (light diagonal hatch in paper)
        full = (
            hatch_lines([(10, 8, 14, 6), (10, 12, 14, 10), (10, 16, 14, 14), (10, 19, 14, 17)], st)
            + poly([(2.5, 5.5), (9, 3.5), (15, 6), (21.5, 4), (21.5, 18.5), (15, 20.5), (9, 18), (2.5, 20)], ink="ink", closed=True)
            + seg(9, 3.5, 9, 18, ink="second")
            + seg(15, 6, 15, 20.5, ink="second")
        )
        simple = (
            poly([(1, 4), (6, 2), (10, 4), (15, 2), (15, 12), (10, 14), (6, 12), (1, 14)], ink="ink", closed=True, simple=True)
            + seg(6, 2, 6, 12, ink="second", simple=True)
            + seg(10, 4, 10, 14, ink="second", simple=True)
        )
        return full, simple

    @reg("panel.slot1")
    def _(st: str):
        # Window frame with a solid docked right-hand rail
        full = (
            rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(15, 3.5, 15, 20.5, ink="ink")
            + poly([(16, 4.5), (20.5, 4.5), (20.5, 19.5), (16, 19.5)], ink="part", filled=True)
        )
        simple = (
            rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + poly([(10, 3), (14, 3), (14, 13), (10, 13)], ink="part", filled=True, simple=True)
        )
        return full, simple

    @reg("panel.slot2")
    def _(st: str):
        # Window frame with a split double-dock rail (two distinct empty right-side panes)
        full = (
            rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(12, 3.5, 12, 20.5, ink="ink")
            + seg(12, 12, 21.5, 12, ink="ink")
            + seg(14.5, 7.5, 19, 7.5, ink="part")
            + seg(14.5, 16.5, 19, 16.5, ink="part")
        )
        simple = (
            rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + seg(7, 2, 7, 14, ink="ink", simple=True)
            + seg(7, 8, 15, 8, ink="ink", simple=True)
            + seg(9, 5, 13, 5, ink="part", simple=True)
            + seg(9, 11, 13, 11, ink="part", simple=True)
        )
        return full, simple

    @reg("pair.side")
    def _(st: str):
        # Side-by-side 2-column split frame (light 4-line hatch in paper)
        full = (
            hatch_lines([(4.5, 7, 10, 7), (4.5, 10.5, 10, 10.5), (4.5, 14, 10, 14), (4.5, 17.5, 10, 17.5)], st)
            + rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(12, 3.5, 12, 20.5, ink="ink")
        )
        simple = (
            rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + seg(8, 2, 8, 14, ink="ink", simple=True)
        )
        return full, simple

    @reg("pair.stacked")
    def _(st: str):
        # Top/bottom 2-row stacked split frame (light 3-line hatch in paper)
        full = (
            hatch_lines([(5, 6, 19, 6), (5, 8, 19, 8), (5, 10, 19, 10)], st)
            + rect(2.5, 3.5, 21.5, 20.5, ink="ink", style=st)
            + seg(2.5, 12, 21.5, 12, ink="ink")
        )
        simple = (
            rect(1, 2, 15, 14, ink="ink", style=st, simple=True)
            + seg(1, 8, 15, 8, ink="ink", simple=True)
        )
        return full, simple

    @reg("pair.maximise")
    def _(st: str):
        # Opposing diagonal outward arrows to top-right and bottom-left
        full = (
            seg(14, 10, 20.5, 3.5, ink="ink")
            + poly([(15, 3.5), (20.5, 3.5), (20.5, 9)], ink="ink")
            + seg(10, 14, 3.5, 20.5, ink="ink")
            + poly([(9, 20.5), (3.5, 20.5), (3.5, 15)], ink="ink")
        )
        simple = (
            seg(9, 7, 14, 2, ink="ink", simple=True)
            + poly([(10, 2), (14, 2), (14, 6)], ink="ink", simple=True)
            + seg(7, 9, 2, 14, ink="ink", simple=True)
            + poly([(6, 14), (2, 14), (2, 10)], ink="ink", simple=True)
        )
        return full, simple

    @reg("pair.restore")
    def _(st: str):
        # Opposing diagonal inward arrows converging on center
        full = (
            seg(20.5, 3.5, 14, 10, ink="ink")
            + poly([(19.5, 10), (14, 10), (14, 4.5)], ink="ink")
            + seg(3.5, 20.5, 10, 14, ink="ink")
            + poly([(4.5, 14), (10, 14), (10, 19.5)], ink="ink")
        )
        simple = (
            seg(14, 2, 9, 7, ink="ink", simple=True)
            + poly([(13, 7), (9, 7), (9, 3)], ink="ink", simple=True)
            + seg(2, 14, 7, 9, ink="ink", simple=True)
            + poly([(3, 9), (7, 9), (7, 13)], ink="ink", simple=True)
        )
        return full, simple

    @reg("pair.focus")
    def _(st: str):
        # Centered focus square flanked by 4 short outward focus ticks
        full = (
            hatch_lines([(9, 10, 15, 10), (9, 12, 15, 12), (9, 14, 15, 14)], st)
            + rect(7.5, 7.5, 16.5, 16.5, ink="ink", style=st, chamfer=1.5, radius=1.5)
            + seg(12, 2, 12, 5, ink="part")
            + seg(12, 19, 12, 22, ink="part")
            + seg(2, 12, 5, 12, ink="part")
            + seg(19, 12, 22, 12, ink="part")
        )
        simple = (
            poly([(5, 5), (11, 5), (11, 11), (5, 11)], ink="ink", closed=True, simple=True)
            + seg(8, 1, 8, 3, ink="part", simple=True)
            + seg(8, 13, 8, 15, ink="part", simple=True)
            + seg(1, 8, 3, 8, ink="part", simple=True)
            + seg(13, 8, 15, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("command.bar")
    def _(st: str):
        # Wide horizontal command-palette bar with prompt > and action dot (slim top hatch in paper)
        full = (
            hatch_lines([(11, 9.5, 16, 9.5), (11, 14.5, 16, 14.5)], st)
            + rect(2, 6.5, 22, 17.5, ink="ink", style=st, chamfer=2, radius=2)
            + poly([(5.5, 9.5), (8.5, 12), (5.5, 14.5)], ink="ink")
            + seg(11, 12, 16, 12, ink="second")
            + [dot(19, 12, 1.25, ink="part")]
        )
        simple = (
            rect(1, 4, 15, 12, ink="ink", style=st, simple=True)
            + poly([(4, 6), (6, 8), (4, 10)], ink="ink", simple=True)
            + seg(8, 8, 12, 8, ink="part", simple=True)
        )
        return full, simple

    @reg("density.next")
    def _(st: str):
        # Four stacked horizontal bars progressively tightening downward
        full = (
            seg(3, 4.5, 21, 4.5, ink="second")
            + seg(3, 10, 21, 10, ink="ink")
            + seg(3, 14.5, 21, 14.5, ink="ink")
            + seg(3, 18.5, 21, 18.5, ink="part")
        )
        simple = (
            seg(2, 2, 14, 2, ink="second", simple=True)
            + seg(2, 6, 14, 6, ink="ink", simple=True)
            + seg(2, 10, 14, 10, ink="ink", simple=True)
            + seg(2, 14, 14, 14, ink="part", simple=True)
        )
        return full, simple

    # =========================================================================
    # WORKSPACES (solve, analyse, reference, finish-, gallery)
    # =========================================================================

    @reg("workspace.solve")
    def _(st: str):
        # 4D hypercube / tesseract projection: nested squares linked by 4 diagonal struts
        full = (
            hatch_lines([(10, 10.5, 14, 10.5), (10, 12, 14, 12), (10, 13.5, 14, 13.5)], st)
            + rect(3, 3, 21, 21, ink="ink", style=st, chamfer=1.5, radius=1.5)
            + poly([(8.5, 8.5), (15.5, 8.5), (15.5, 15.5), (8.5, 15.5)], ink="ink", closed=True)
            + seg(3, 3, 8.5, 8.5, ink="second")
            + seg(21, 3, 15.5, 8.5, ink="second")
            + seg(21, 21, 15.5, 15.5, ink="second")
            + seg(3, 21, 8.5, 15.5, ink="second")
        )
        simple = (
            poly([(2, 2), (14, 2), (14, 14), (2, 14)], ink="ink", closed=True, simple=True)
            + poly([(6, 6), (10, 6), (10, 10), (6, 10)], ink="part", closed=True, simple=True)
            + seg(2, 2, 6, 6, ink="second", simple=True)
            + seg(14, 2, 10, 6, ink="second", simple=True)
            + seg(14, 14, 10, 10, ink="second", simple=True)
            + seg(2, 14, 6, 10, ink="second", simple=True)
        )
        return full, simple

    @reg("workspace.analyse")
    def _(st: str):
        # Coordinate L-axes with rising piecewise trendline and data nodes
        full = (
            poly([(3.5, 3.5), (3.5, 20.5), (21, 20.5)], ink="second")
            + poly([(5.5, 16.5), (10, 11.5), (14, 14), (19.5, 6)], ink="ink")
            + [dot(10, 11.5, 1.5, ink="part"), dot(19.5, 6, 1.5, ink="part")]
        )
        simple = (
            poly([(2, 2), (2, 14), (14, 14)], ink="second", simple=True)
            + poly([(4, 11), (7, 7), (10, 9), (14, 3)], ink="ink", simple=True)
        )
        return full, simple

    @reg("workspace.reference")
    def _(st: str):
        # Open two-page reference book spread with central binding spine (fine hatched page in paper)
        full = (
            hatch_lines([(14, 8, 19, 7.5), (14, 12.5, 19, 12), (14, 16, 19, 15.5)], st)
            + poly([(12, 6), (3, 4.5), (3, 18.5), (12, 20)], ink="ink")
            + poly([(12, 6), (21, 4.5), (21, 18.5), (12, 20)], ink="ink")
            + seg(12, 6, 12, 20, ink="second")
            + seg(6, 9.5, 9.5, 10, ink="second")
            + seg(14.5, 10, 18, 9.5, ink="second")
        )
        simple = (
            poly([(8, 4), (2, 3), (2, 13), (8, 14)], ink="ink", simple=True)
            + poly([(8, 4), (14, 3), (14, 13), (8, 14)], ink="ink", simple=True)
            + seg(8, 4, 8, 14, ink="second", simple=True)
        )
        return full, simple

    @reg("workspace.finish-")
    def _(st: str):
        # Finish mast + bold stepped pennant flag with finish band (light hatch in paper)
        full = (
            hatch_lines([(7, 6.5, 17, 6.5), (7, 9, 15, 9), (7, 11.5, 17, 11.5)], st)
            + seg(5.5, 3, 5.5, 21.5, ink="ink")
            + poly([(5.5, 4), (19.5, 4), (16.5, 9), (19.5, 14), (5.5, 14)], ink="ink")
            + seg(11.5, 4, 11.5, 14, ink="part")
        )
        simple = (
            seg(3, 2, 3, 15, ink="ink", simple=True)
            + poly([(3, 2), (14, 2), (11, 6), (14, 10), (3, 10)], ink="ink", simple=True)
            + seg(8, 2, 8, 10, ink="part", simple=True)
        )
        return full, simple

    @reg("workspace.gallery")
    def _(st: str):
        # Large top exhibition plate over 3 bottom thumbnail tiles (fine diagonal hatch in paper)
        full = (
            hatch_lines([(5.5, 11.5, 10.5, 5.5), (9.5, 11.5, 14.5, 5.5), (13.5, 11.5, 18.5, 5.5)], st)
            + rect(3, 3.5, 21, 13.5, ink="ink", style=st, chamfer=1.5, radius=1.5)
            + poly([(3, 16.5), (7.5, 16.5), (7.5, 20.5), (3, 20.5)], ink="second", closed=True)
            + poly([(9.5, 16.5), (14.5, 16.5), (14.5, 20.5), (9.5, 20.5)], ink="part", closed=True)
            + poly([(16.5, 16.5), (21, 16.5), (21, 20.5), (16.5, 20.5)], ink="second", closed=True)
        )
        simple = (
            rect(2, 2, 14, 9, ink="ink", style=st, simple=True)
            + seg(2, 13, 5, 13, ink="second", simple=True)
            + seg(7, 13, 9, 13, ink="part", simple=True)
            + seg(11, 13, 14, 13, ink="second", simple=True)
        )
        return full, simple

    return S
