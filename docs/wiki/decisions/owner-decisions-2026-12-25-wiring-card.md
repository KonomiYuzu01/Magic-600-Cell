---
id: owner-decisions-2026-12-25-wiring-card
type: decision
status: verified
visibility: public
summary: Owner decisions of 25 December 2026 on the wiring card - what a filter leaves out, light and colours, two additions to the frozen D03, the Jumble scramble, seeds as text, and no lock by itself.
related: [owner-decisions-2026-12-25-k2-picks, owner-decisions-2026-12-24-jumble-entry, owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-12-25-solved-by-labels]
supersedes: []
claims:
  - {id: filter-rest, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: light-and-colours, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: beyond-d03, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: jumble-scramble, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: seeds-as-text, evidence_kind: decision, checked_at: 2026-12-25}
  - {id: no-lock-by-itself, evidence_kind: decision, checked_at: 2026-12-25}
---

# Owner decisions: the wiring card (25 December 2026)

## What a filter leaves out (filter-rest)

The pieces that a filter leaves out are drawn faded and thin. They cannot be picked. This replaces the picked shrinking to 80 %.

## Light and colours (light-and-colours)

The changes that were recommended after the pictures at real size are taken, but the rim light and the fog stay as they were picked. So: the dome,
the dark edge and the line around a cell only near; the protection ring as a thicker edge, with a thin companion line where stickers are small; the
colours of icons, macros and scripts each moved a small step so that a colour-blind reader tells them apart; marks with a thin edge in the colour of the
ground; a brighter secondary text and a dark grey menu ground in Graphite; early to late in blue-greys from weak to strong. The picked sticker
colours stay. All effects together still have to pass the frame-rate gate.

## Two additions to the frozen D03 (beyond-d03)

- **A recording made with Jumble on can be played to look at it.** This is a narrow exception to ADR-D03.16, whose text is not edited: the replay stands apart from
  the present solve, changes nothing in it, and gives no turn to commit.
- **Small functions enter this round:** a note at a solve, a picture and a record of a solve as files, the settings of sound and of rewards, one value of the
  display mode for the fourth direction, and two sources of views. Each gets its row in the command table with the package that builds it.

## The Jumble scramble (jumble-scramble)

This answers JI.38 and EH-30 of [jumbling-interfaces.md](../../progress/1.0/jumbling-interfaces.md). A jumbled solve is mixed in two steps:

1. about 10,000 ordinary turns on the lattice, so that the pieces are thoroughly mixed;
2. then 1,000 jumble steps by default, the cap and the angle drawn uniformly; a step that is blocked is drawn again. The solver can change this length.

The scramble stays hidden from ordinary reads and is no turn of the solver's.

## Seeds as text (seeds-as-text)

The page of an orbit may show its seeds as text in every solve, with a button that copies. The program places none of them into a draft or the library, ranks none
and proposes none. What the solver pastes and saves is the solver's own macro. This widens the reading of 1 December 2026, which covered only the
learning sequence; the [solving-aid boundary](owner-decisions-2026-12-06-solving-aid-boundary.md) is otherwise unchanged.

## No lock by itself (no-lock-by-itself)

A finished orbit does not lock itself. One line says that it is finished, with a button that locks it. Every turn moves stickers of every orbit, so a lock ends
live turning, and that is the solver's own choice. This replaces the automatic lock in [solving-workflow.md](../../progress/1.0/solving-workflow.md).
