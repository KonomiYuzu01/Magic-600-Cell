---
id: owner-decisions-2026-12-06-solving-aid-boundary
type: decision
status: verified
visibility: public
summary: Owner decision of 6 December 2026 on the exact boundary of the 3 November 2026 principle that a solving aid a solver develops and understands does not count as the program giving a solution - own tools are the solver's own or forked built-in modules on the base tier; they may search, rank and select and run only when the solver starts them; their results reach the puzzle only as source-named previews that the solver commits; shipped and built-in functions still never search, rank or choose a target; understanding is not tested and the solve record is the evidence; imported tools give no solving preview; one boundary covers both puzzles; policy table version 1 already implements it.
related: [owner-decisions-2026-11-03, owner-decisions-2026-10-17-repair-pairs, owner-decisions-2026-11-26-lq2, owner-decisions-2026-12-06-lp6-freeze, owner-decisions-2026-12-06-d03-run-and-language]
supersedes: []
claims:
  - {id: solving-aid-boundary, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: boundary-in-policy-v1, evidence_kind: decision, checked_at: 2026-12-06}
---

# Owner decision, 6 December 2026: the exact boundary of a solver's own aids

**How the decision came about.** The briefing's human-solve boundary (owner, 2 October 2026) gained a principle on
[3 November 2026](owner-decisions-2026-11-03.md): a tool that solvers develop themselves, through the built-in base
tools and while understanding its principle, and that assists solving, does not count as the program outputting a
solution. The owner and the integrator were to set its exact boundary together; until then the built-in tools kept the
boundary of 2 October and [17 October](owner-decisions-2026-10-17-repair-pairs.md). On 6 December the owner asked
the integrator to draft the boundary before ADR-D03's reduced run. The integrator drafted B1 to B8 from the decisions
above, [LQ2's joint setting](owner-decisions-2026-11-26-lq2.md) and chapter 7 of the language architecture
(BND.3, BND.8, BND.61, BND.64, BND.72), with a stricter and a looser alternative. The owner replied (translated):
"All as recommended", which takes B1 to B8 as drafted.

## The boundary (solving-aid-boundary)

1. **What counts as the solver's own tool.** A module the solver writes in 600 Cell Script, of author class `own`, or a
   fork of a built-in tool (`forked_built_in`, under LQ2's three limits), that calls only the functions and rows of
   policy table version 1's base tier. In a solving session two kinds are not the solver's own: a fork of a research
   library entry, and another person's module (`imported`).
2. **What an own tool may do.** Everything the base tier allows: read state, and search, minimise, rank and select over
   twists, words and caps, including marking its own result as the best. Its running time is bounded by the run limits
   and the safe stop. It runs only when the solver starts it, never by itself.
3. **How its results reach the puzzle.** Only as a preview that names its source. A commit is always one action of the
   solver (`operation.execute`), one commit per action; no tool commits by itself. A preview that would complete the
   puzzle is allowed: the outcome is not the test (BND.8).
4. **What the program itself never does** (unchanged). In a solving session no shipped or built-in function searches,
   minimises, ranks or selects, chooses a target for the solver, or starts work on a cap the solver did not name
   (BND.64). Built-in lists stay neutral and unranked (17 October 2026). The only exceptions remain the setup search for
   a target the solver names and the jumbled puzzle's repair-pair list. Research output never becomes a solving preview
   (BND.61).
5. **Understanding and the record.** The software does not test understanding (BND.72) and sets no competence gate
   (LQ14). Understanding is the solver's own responsibility; the record says what was used. Every preview names its
   source, and the solve record's `AssistanceSummary` records the aids used (LQ2). A public claim that a solve is the
   solver's own rests on that record.
6. **Sharing.** Another person's tool gives no preview in a solving session, and the state it read is not shown. A
   solver who understands such a tool and writes it again themselves has an own tool. The program cannot tell a rewrite
   from a copy, so this point rests on the solver's conduct and the record, as LQ2's decision already says.
7. **Both puzzles.** The same boundary holds for 600-cell-Full and the jumbled puzzle. The repair-pair exception stays
   limited to the jumbled puzzle's descent.
8. **How it is recorded.** This page is the reading of BND.3; chapter 7 is frozen text and is not edited.

## Effect (boundary-in-policy-v1)

Policy table version 1 (overlay OV-5, [LP6's exit](owner-decisions-2026-12-06-lp6-freeze.md)) already implements
points 1, 3, 4 and 6, so no code changes. A later change to the table is a new version (OV-5 version 2). ADR-D03's
reduced run and K2's full run work under this boundary; an agent's request that the program choose or output a
solving move is recorded as a boundary finding, not as language friction
([ADR-D03's run](owner-decisions-2026-12-06-d03-run-and-language.md)).

The two alternatives on the card are on record and were not taken:
- stricter: an own tool that searches or ranks in a solving session would carry the solver's own principle note,
  recorded in the solve record, or give no preview;
- looser: another person's tool would give previews in a solving session, marked `imported` in the solve record.
