---
id: owner-decisions-2026-12-07-adr-d03-a4
type: decision
status: verified
visibility: public
summary: Owner decisions on ADR-D03's A4 (7 December 2026) - every recommended option except eight picks (T2-Q2 3, T2-Q7 3, T4-Q6 2, T5-Q1 2, T5-Q2 2, T5-Q6 2, T5-Q11 2 and the conflict T2-K2 o, which gives R4:35 one exception for the state arrow); O-1 accepts the pan's core-interface change under PHS.52 and O-2 narrows hand-opened side docks in windowed mode; the same day, Fable writes ADR-D03's text, framework and build while the Opus quota is short, Fable sessions run at effort xhigh and compact at about 400K tokens, and measurement waits until the next week.
related: [owner-decisions-2026-12-06-d03-run-and-language, owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-26-adr-d02-a4, owner-decisions-2026-11-23-a7-freeze, owner-decisions-2026-11-22-adr-line-evening, renderer-freeze]
supersedes: []
claims:
  - {id: a4-recommended-except-eight, evidence_kind: decision, checked_at: 2026-12-07}
  - {id: t2-k2-r4-35-exception, evidence_kind: decision, checked_at: 2026-12-07}
  - {id: o1-pan-core-interface, evidence_kind: decision, checked_at: 2026-12-07}
  - {id: o2-windowed-docks, evidence_kind: decision, checked_at: 2026-12-07}
  - {id: fable-builds-d03, evidence_kind: decision, checked_at: 2026-12-07}
---

# Owner decisions on ADR-D03's A4 (7 December 2026)

**How the decisions came about.**
- ADR-D03's A4 card went to the owner as one private pick page, with the recommended option first
  ([plan](../../progress/1.0/adr-d03-plan.md), section 6). It was built from A3's five topics and the results of both
  solver-agent runs. It held 44 questions, 13 conflicts between the topics' proposals and the owner's earlier
  decisions or frozen text, and 2 fix-first items (O-1 and O-2).
- On 7 December 2026 the owner picked on the page and told the integrator in chat that A4 was submitted. The page's
  own submit flag never reached its store. The integrator read the 59 stored picks back and listed the eight that
  differ from the recommended options. The picks and their options are in the private record.

**What this page does not do.**
- It does not accept ADR-D03. The owner accepts it after the rest of the build (plan section 8, item 4).
- It edits no frozen text. T5-Q11's pick is recorded as the reading of ADR-D01.26, not as a change to it (T5-K2,
  proposal). T2-K2 is the one place where the owner's own rule changes; section 2 records how.

## 1. The picks

Every item takes its recommended option, except these eight:

| Item | The owner's pick |
| --- | --- |
| T2-Q2 | History is driven by selection only, plus an outline in the main view pair showing where the entry's moved blocks are now. The outline is the only Look Lab check. |
| T2-Q7 | As the recommended option (presets store definitions only, and the pick layer changes only by its own key), but each class's opacity is continuously adjustable instead of having three levels. |
| T4-Q6 | As the recommended option (a notice line naming the key, the command, its arguments and the result, in labels), plus the view's status line. |
| T5-Q1 | The learning ladder is drawn as a sequence diagram on the Learn board, which needs art. |
| T5-Q2 | Every key that can act shows its label, and disclosure only adds a mark. With T5-K1 (proposal), "open" means "marked as newly disclosed". |
| T5-Q6 | Radial menus get a drag editor as well as the palette's row menu and the keymap file. |
| T5-Q11 | Esc arms first, then stops: the first global Esc arms (drawn on the job's ring and the Esc keycap) until any other input, and the second stops the job. |
| T2-K2 | The Wanted-to-Target state arrow is drawn on the main view pair (section 2). |

Picks that take the recommended option include:
- T3-Q10 (A): a stratified estimate, with h set by the keystroke model rather than timed by the owner, so the
  result stays synthetic.
- Every other conflict, T1-K1 to T5-K3, takes the proposal.

## 2. The state arrow and R4:35

The owner's rule of 22 November 2026 (ADR-D01.4 item 7, revision 4) is that length carries quantity. A7 limited
its use to the rail's residual level. An arrow from Wanted to Target is a projected distance: its length depends on
the camera, not on a quantity. The owner picked the arrow anyway, so the rule gains one exception: this arrow states
no quantity by its length.

The mathematician's check corrected how the arrow's degenerate case is drawn. The projection loses two directions,
so where Wanted and Target overlap on screen, an overlap mark is drawn, never an empty arrow. The mark is signed
toward or away only where the two ends' depth differs by a margin. ADR-D03 sets out the six cases.

## 3. The fix-first items

- **O-1, pan (option 1).** The owner accepts the renderer core interface change that pan needs, under renderer
  freeze PHS.52 ([renderer freeze](renderer-freeze.md)): a per-view picture offset, core ABI 11. It was built in
  ADR-D03 and proved on a free GitHub Windows runner. The frame-rate gate waits for the owner's machine.
- **O-2, windowed docks (option 1).** In windowed mode, side docks the solver opens by hand narrow with the window
  like the automatic ones. When a dock is too narrow, its content scrolls sideways.

## 4. How the rest of ADR-D03 runs (7 December 2026)

- While the Opus quota is short, Fable (`claude-fable-5-2`) writes ADR-D03's text, the build framework's part 2 and
  the build. The integrator reads, merges and records. This replaces "Fable writes the framework and Opus builds"
  for ADR-D03 only.
- Fable sessions run at reasoning effort xhigh and compact at about 400K tokens of context.
- Most of the build comes first. Measurement waits until the next week: the frame-rate gate, PresentMon and the
  owner's machine sitting. Until then, progress is shown as screenshots and short frame bursts from a free GitHub
  Windows runner, on sample data. These are progress pictures, never Windows/DirectX or performance evidence.
