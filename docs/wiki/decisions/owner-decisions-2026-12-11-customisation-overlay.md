---
id: owner-decisions-2026-12-11-customisation-overlay
type: decision
status: verified
visibility: public
summary: Owner decision of 11 December 2026 - customisation follows the integrator's three zones (a read-only kernel checked by digest at startup, a product zone changed only through one versioned overlay with a one-key safe mode, and the solver's free user zone), built in 6cs-1 with no new effect, IR version or policy row, as a K2 step right after wiring round 1 and before run 1, with its cost kept down; a program that rewrites the program's own files is not pursued.
related: [owner-decisions-2026-12-07-k2-plan, owner-decisions-2026-12-06-lp6-freeze, owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-11-06, owner-decisions-2026-12-09-k2-waits-for-taste-lab, owner-decisions-2026-10-02]
supersedes: []
claims:
  - {id: customisation-three-zones, evidence_kind: decision, checked_at: 2026-12-11}
  - {id: customisation-in-k2-after-wiring-1, evidence_kind: decision, checked_at: 2026-12-11}
  - {id: customisation-within-6cs-1, evidence_kind: decision, checked_at: 2026-12-11}
  - {id: customisation-cost-kept-down, evidence_kind: decision, checked_at: 2026-12-11}
---

# Owner decision on customisation: three zones, after K2's first wiring round (11 December 2026)

On 11 December 2026 the owner asked whether 600 Cell Script could edit the program's own files from inside the
program, for the most freedom, and what a `6cs-2` built for that would cost. The integrator advised against the literal
reading and proposed three zones instead. Asked for the size of the work, it checked the code and corrected two points
of its first answer: the product shell is already largely data-driven, and the zones need no language change. The
owner then decided. The owner's words, translated: "The three zones as you suggested; put it in K2 after the first
wiring round; no pull request needed."

## The decision

- **Three zones** (customisation-three-zones).
  - The kernel zone: the engine, the checkers, the model files, the policy table and the session store. No program,
    overlay, setting or theme changes it. The shipped files are checked against the release's digest list at startup.
    The session store keeps its own checks, and no program reaches it, since session-file access is never granted
    (LG3.8).
  - The product zone: layouts, panels, menus, the presentation of commands, themes, keymaps and the built-in modules
    written in `.6cs`. Its shipped files are never edited. The solver's changes live in one versioned overlay that the
    program lays over them at startup, and one key starts the program without it (safe mode).
  - The user zone: the solver's own modules, settings and workspaces, free to the solver. A program reaches it only
    through the existing granted-file effect.
  - Every write to the overlay is prepared as a preview, takes effect only when the solver confirms it, and can be
    undone.
- **Where it sits in K2** (customisation-in-k2-after-wiring-1): right after wiring round 1 and before run 1
  (`docs/progress/1.0/k2-plan.md`, between steps 3 and 4). It cannot come earlier: until wiring round 1, ADR-D03's
  interface runs on sample data, and the wiring would rewrite the work.
- **Within `6cs-1`** (customisation-within-6cs-1). The zones add no effect, capability or IR version. Layout, keymap
  and panel changes use the existing view and workspace effects. Saving a default or replacing a tool is the solver's
  own confirmed action, so no program gains authority.
- This record goes onto main without a pull request, as pure documentation (owner, 11 December 2026). The code that
  builds the step keeps its pull requests and the sprint rules' read, since `rust/*`, `renderer/*` and `schemas/*` are
  critical paths.

## What already exists

The integrator's check of 11 December 2026:

- Layouts are data. `tools/looklab/data/layouts/` holds four layouts in format `magic600-look-layout` version 1. Their
  regions are of the kinds stage, global, local, panel and overlay, and each is shown in named contexts.
- The command layer keeps a layout history: workspace rows of undo class `layout`, stepped by `layout.undo` and
  `layout.redo`, journaled as workspace transactions and rebuilt on reopen (`rust/c600-command/tests/layout_history.rs`).
  Its keymap takes bindings (`rust/c600-command/src/keys/keymap.rs`).
- Themes are design tokens, which the solver may tune ([owner, 2 October 2026](owner-decisions-2026-10-02.md)).
- ADR-D03's interface carries a sample script that rearranges the layout, changes the density and binds a key from
  `.6cs` (`tools/looklab/data/samples/layout.6cs`, on sample data).
- K2's script customisation is planned in two batches over three routes: entry points that run view and workspace rows,
  view scripts that publish display plans and free-view content, and data files that load themes, token overrides,
  keymaps and layouts (`docs/progress/1.0/adr-d02-build-framework.md`, K2's order of 27 November 2026).
- The policy table has a class for a solver's fork of a built-in tool, `forked_built_in`, with the same reach as `own`
  (`docs/language/policy.md`).
- ADR-D01.4 lists what no script, setting or theme can change: commits stay the solver's own action and are never
  scriptable, the main views show the committed state, script-drawn areas carry a visible frame, and the meaning of
  each state and encoding role stays fixed.

## What the step builds

The integrator's estimate is about 10,000 lines with tests. At the measured pace that is two to three days of code,
and about a week with reviews, integration and the owner-machine check. For scale, by commit records: ADR-D02 took
about eight days from plan to freeze and added about 32,000 lines of code; ADR-D03 took about nine days and added
about 54,000.

1. The layout, density, keymap and theme functions in the language's library, served by the command layer's existing
   rows (about 1,500 lines, less if wiring round 1 has wired them).
2. The overlay: one versioned file in the user zone with the solver's layouts, keymap, theme values and tool
   replacements, laid over the shipped product at startup. A damaged overlay is set aside and reported, and never
   stops startup. Safe mode starts without it (about 3,000 lines).
3. Forking a built-in module written in `.6cs` (40 shipped files) into the solver's own copy, which replaces it until
   reverted. Modules built in Rust cannot be forked. A fork is `forked_built_in` and keeps the solving-aid boundary
   ([6 December 2026](owner-decisions-2026-12-06-solving-aid-boundary.md)) (about 1,000 lines).
4. Docking the solver's own view in a panel slot (about 1,000 lines). It uses the second batch of script
   customisation, view scripts that publish free-view content. If that batch is not wired by then, this part lands
   with it.
5. Integrity: the startup digest check of the kernel zone, and the overlay's digest in every run record and evidence
   record, so that a report can be reproduced (about 1,500 lines).
6. ADR-D01.4 enforced against overlays, and one rule of the step's own: no overlay hides or rebinds the safe-mode
   entry (about 500 lines).
7. Tests and one product-window script (about 2,000 lines).

Done when the six flows and every reference script pass both with an overlay and in safe mode, a damaged overlay never
stops startup, and the frame-rate check under "Owner items" passes.

## Cost

The same day the owner added, translated: "Remember: this work must keep its cost down"
(customisation-cost-kept-down). The step therefore:

- builds only on what already exists, with no framework and no language feature of its own;
- lands as one pull request for the whole step, checked by CI's fast tier and the sprint rules' one read by a fresh,
  smaller Claude subagent, with no Codex review and no Gemini, GCP or API spend;
- has one builder at a time, in its own worktree, with no workflow fan-out; Fable joins only on escalation;
- tests by running the existing six-flow checks and reference scripts with an overlay and in safe mode, plus one
  product-window script, and adds no suite of its own;
- takes no owner sitting and no solver-agent run of its own: its frame-rate check joins the next sitting on the
  owner's machine;
- stays within its estimate of about 10,000 lines and a week. If it outgrows that, the integrator proposes on the next
  owner card to move item 4 and then item 3 after 1.0, instead of growing the step.

Keeping the cost down never drops a check or lowers the model or the effort (`AGENTS.md`, "Context and retrieval").

## What it does not change

- No policy row is expected: these functions read no puzzle state and select nothing. If one turns out to need a row,
  it waits for K2's language revision window (step 10), and the step ships without it. The window's question whether
  `6cs-2` can sit beside `6cs-1` is unchanged.
- Capability separation, the human-solve boundary, ADR-D01.4, the OV-5 boundary and the model boundary are unchanged.
  Shaders still compile offline: scripts compose the shipped encodings, precompiled variants and token values.
- The literal reading, a program that rewrites the program's own files and rebuilds it, is not pursued. It would let a
  program rewrite its own checkers and the solving-aid boundary, turn every shared module into a way to run arbitrary
  code, and need the product's compilers on the solver's machine, the C++ compiler among them, which cannot ship with
  the program. The public source stays the way to change the program itself.

## Owner items

- One frame-rate check with a heavy overlay on the owner's machine, in the next sitting there (run 1's, or the art
  step's full frame-rate gate), not in a sitting of its own. Headless results do not count for it.
- No new API spend: the step's code uses the subscription.
