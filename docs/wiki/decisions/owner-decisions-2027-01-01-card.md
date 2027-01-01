---
id: owner-decisions-2027-01-01-card
type: decision
status: verified
visibility: public
summary: Owner decisions of 1 January 2027 on fourteen open questions - no API for the remaining windows and art for now, the limits and two counting rules of solver run 2, what another author's script may draw, small window matters, and a ZIP with only the application as the release.
related: [owner-decisions-2026-12-31-72-hours, owner-decisions-2026-12-31-styles, owner-decisions-2026-12-31-adr-round, owner-decisions-2026-12-27-solver-runs, owner-decisions-2026-12-26-expert-automation, owner-decisions-2026-12-06-solving-aid-boundary]
supersedes: []
claims:
  - {id: card-pace, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: card-run-2, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: card-boundary, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: card-windows, evidence_kind: decision, checked_at: 2027-01-01}
  - {id: card-release, evidence_kind: decision, checked_at: 2027-01-01}
---

# Owner decisions: the card of 1 January 2027

The owner answered fourteen open questions in one go: everything as recommended, except the form of the release, which the owner set.

## The pace (card-pace)

The remaining windows, the art round and wiring round 2 use no paid API for now. They go on with the subscription after its weekly reset on 4 January 2027. The owner sets a cap if it should go faster.

## Solver run 2 (card-run-2)

| | Decisions | Actions | Hours |
| --- | --- | --- | --- |
| The long unit on the standard puzzle (ES) | 11,000 | 60,000 | 50 |
| The long unit on the jumbled puzzle (EJ) | 900 | 5,400 | 22.5 |

- A short unit that the surroundings ended (the client does not answer, the window lost the focus) may be played again, and the new one counts. Nothing else is a reason, and both records stay.
- "At most ten inputs from a finished orbit to the first preview in the next" ([26 December](owner-decisions-2026-12-26-expert-automation.md)) counts from the moment the result of the last commit stands on the screen. Looking around counts too.
- The solver is not told seeds that are known from run 1. It finds its own.

## What another author's script may draw (card-boundary)

- A script of another author that has read the state of a solve draws nothing in a view, also after the solver's consent. Overlay OV-5 stays as it is.
- A drawing of another author that reads no state names no piece.

## The program (card-windows)

- A solve that was finished on another line of its history is shown as finished, and the line is named.
- The fourth direction gets no change of the render core: whole cells do not move as one body, and the depths stay as they are.
- The export of the log leaves the notebook and the plan's remarks out unless the solver ticks them.
- Undo and redo of the desk are Ctrl+Shift+Z and Ctrl+Shift+Y. The old keys are AltGr on some keyboards.
- Small matters of look (colours of the macro tiles and the targets, the history list, widths of the docks in a small window, whether the filter hides fully by default, names of the four parts of Learn) are built as they are. The owner picks once, in front of the real program.
- A very long 0.4 solve cannot be imported under the frozen migration format; it is refused in words and nothing is lost. The format stays for now. The owner first looks how long the solve in question is.

## The release (card-release)

- A ZIP, as Hyperspeedcube has, and no installer.
- The project's own icons, no bought or borrowed set.
- The ZIP holds only the application, with what it needs to run.
- Credits and licences therefore stand in the program, in Learn under "About and licences".
