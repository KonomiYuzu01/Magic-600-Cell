---
id: owner-decisions-2026-12-06-d03-run-and-language
type: decision
status: verified
visibility: public
summary: Owner decisions of 6 December 2026 on ADR-D03's reduced solver-agent run and the language's freedom - the run belongs inside A1 to A4, in a fixed order (A1; the rows the run needs; Fable's sealed defects; the run on GCP with J0's reach half, beside A2; A3 on the run's findings; A4 with its results); the run goes to a GCP Windows Spot instance under the sprint's GCP rules once the owner approves the integrator's plan; the owner took every recommended option on one card - the agents on the subscription in a Claude cloud session, one deploy key for the private repository as the only key on GCP, a USD 40 cap in code and an acceptance re-run; both solver-agent runs record language friction by layer; library gaps close at any time and the other layers wait for one revision window after K2's full run.
related: [owner-decisions-2026-12-06-solving-aid-boundary, owner-decisions-2026-11-22-adr-line-evening, owner-decisions-2026-11-26-release-order, owner-decisions-2026-11-30-sprint, owner-decisions-2026-11-03, owner-decisions-2026-11-26-lq2, owner-decisions-2026-12-06-ir-freeze]
supersedes: []
claims:
  - {id: reduced-run-inside-a1-a4, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: reduced-run-on-gcp, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: one-card-before-the-run, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: language-friction-by-layer, evidence_kind: decision, checked_at: 2026-12-06}
  - {id: second-edition-reading, evidence_kind: source, checked_at: 2026-12-06}
---

# Owner decisions, 6 December 2026: ADR-D03's reduced run and the language's freedom

**How the decisions came about.** On 6 December the owner wrote to the integrator in Chinese, after the merged ADR-D03
plan (pull request 474) put the reduced solver-agent run after the build. The owner's message is translated below by
item. The freeze of the IR and LP6 before Monday 7 December, 14:00 London, keeps priority over all of it.

## Decisions

- **The reduced run belongs inside A1 to A4** (reduced-run-inside-a1-a4), as the owner decided at the start of ADR-D03
  ([22 November 2026](owner-decisions-2026-11-22-adr-line-evening.md), item 4;
  [26 November 2026](owner-decisions-2026-11-26-release-order.md), decision 3). Placing it after the build was wrong.
  The order is:
  1. A1, done;
  2. the rows the run needs, as the plan's section 7.6 lists them, including D03-L-03 (the Learn ladder), D03-L-06 (the
     level fixtures with Try) and D03-T-01 (the run's driver and report);
  3. Fable writes the planted UX defects and seals them;
  4. the reduced run on GCP, with J0's reach half; A2 runs at the same time;
  5. A3's design table takes the run's findings as input;
  6. A4's pick page carries the run's results.
  The plan was corrected in pull request 476, and Fable's build framework puts the run's rows and the sealed defects
  first. The owner will put the original text of the solve-test plan adopted on 23 November into the private
  repository if it is found on the owner's computer.
- **The run goes to GCP** (reduced-run-on-gcp), under the [sprint's](owner-decisions-2026-11-30-sprint.md) GCP rules:
  - the integrator first checks whether the shell's script interfaces (`d02_run.py`, `track_j.py`, J0's reach) run
    without a window, which decides whether a GPU instance is needed, and then puts a plan to the owner;
  - a Windows Spot instance with `--max-run-duration`;
  - Godot 4.7.2 .NET from the zip that `tools/toolchain.lock.json` pins, with its SHA-256 checked;
  - sample data only; `work/loop-memory/`, personal databases, private Taste Lab images and keys are never uploaded;
  - a cost estimate, and a hard cap in code.
  A result from the instance is functional evidence only, never Windows/DirectX evidence for the renderer gate.
- **One owner card before the run** (one-card-before-the-run). The integrator listed the open questions in one message,
  with the recommended option first, and the owner replied (translated): "All as recommended." So:
  - **The agents** run on the subscription, as Claude Code subagents in the integrator's cloud session. Each unit is a
    step script that a driver with no model calls plays on the instance, so no Claude or API credential goes to GCP and
    no API is used; A1's conflict 7 does not arise.
  - **Hand-off.** Files pass between the session and the instance through the owner's private repository, with one
    deploy key that works only on that repository. Its private half is kept in GCP Secret Manager, only the runner
    account can read it, and it is deleted after the run. It is the one key on GCP, an exception the owner allowed to
    the sprint's rule that no key is uploaded.
  - **The GCP plan**:
    - a Windows Server 2025 Spot instance, `c2d-standard-16`, with `--max-run-duration`, the product window on WARP
      in an auto-logged-on console session;
    - a probe of one to two hours first, and an NVIDIA T4 under the same cap if WARP fails;
    - installs from official sources with pinned versions and hashes, on the instance only: Git, CPython 3.14.7, the
      .NET SDK 10.0.401, Rust, Visual Studio Build Tools and a Windows SDK, and Godot from the lockfile's zip;
    - uploads limited to the public source, sample data and fixtures, the batch files, the sealed defect list and
      J0's reach inputs;
    - a hard cap in code of USD 40 for the probe, the run and the acceptance re-run together, counted at each
      instance's worst case. The integrator estimates about USD 6 to 11 per run.
      Replaced on 9 December 2026: the cap rose to USD 50 so that a second acceptance run could start
      ([decision](owner-decisions-2026-12-09-d03-acceptance.md)).
  - **J0's reach half** runs against D02's frozen build. The owner uploads its inputs (D02's frozen build and J0's
    record) once from the owner's computer.
  - **Acceptance.** The same driver runs again after the rest of the build as ADR-D03's acceptance, with a fresh sealed
    defect list.
  - **The boundary.** The precise boundary of the 3 November principle is B1 to B8, recorded on
    [its own page](owner-decisions-2026-12-06-solving-aid-boundary.md).
- **Language friction is recorded by layer** (language-friction-by-layer). Both runs (D03's reduced run and K2's full
  run) record every point where an agent wanted to do something and could not, labelled by layer: the built-in library,
  the kernel rows, the policy table (OV-5), or the syntax and IR.
  - Library gaps may be closed at any time.
  - The other three layers are gathered into one revision window after K2's full run and before stage 2 freezes, and are
    settled on one owner card.
  - The integrator also reports whether a `6cs-2` can sit beside `6cs-1` and what LP1's frozen migration format says
    about version changes (below).

## What the integrator found on a second edition

(second-edition-reading) The frozen texts allow more than one edition: a source names its edition (LG1.1, LG1.2), a
module's lock fixes the editions and the IR of its closure (LG5.3, LG5.7), and LP1 froze only the language-neutral data
core, so the syntax, the IR and the module formats change through recorded editions (PS2.10). A change of stored data
is a one-way, recorded migration that keeps the old bytes (LG5.10, PS2, FP.29). The code holds one edition constant
(`6cs-1`) and one IR, executor and counter identity, so a second edition needs an edition set, a grammar and a lowering
per edition, and an edition-aware formatter. If `6cs-2` lowers to `c600-ir-1`, no IR, executor or counter identity
changes, which is the cheapest path. Neither path needs a new model identity, and `6cs-1` programs need no migration to
sit beside `6cs-2`; converting one is an FP.29 migration. Adding an edition changes signed names, so it is an owner
decision, taken in the revision window.

About 15 other persisted-format identifiers in code still carry a `-draft` suffix (the run record, its key and policy
versions, the build key, the resolver, the tool and session wires, the command journal, the check report, research
metering and evidence). No user data carries them. The integrator proposes renaming them in one commit inside the
revision window.
