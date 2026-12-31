# Stage 3: the plan

Status: the owner's choice of 9 December 2026, the recommended option: stage 3's acceptance runs on the owner's machine
first, in three rounds and at most four, with two agents (a scenario writer and a reproducer) and the seven bug-fix
measures below. The owner set the two-agent idea and the owner's machine as the first place to test; the integrator
proposed the rest. It works inside the order of 26 November 2026, decision 6: stage 3 runs only the full-volume
acceptance and bug fixes, and touches stage 2's work only for things that affect the program
(`docs/wiki/decisions/owner-decisions-2026-11-26-release-order.md`). No Codex plan check under the sprint rules. The
wiki records the owner decision at the next milestone exit.

## 1. What stage 3 is

- Stage 3 starts after stage 2 freezes with the program's first version (K2's step 12, `k2-plan.md`).
- It is the full regression that `AGENTS.md` "Verification" names for stage 3, run together:
  - every product-window script and the gate rows;
  - the slow and full-replay suites;
  - the owner-machine runs, with the two-minute look at the frame rate (the long runs are dropped:
    [owner, 31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-scripts-glsl-frame-rate.md));
  - and the acceptance scenarios of section 3.
- It confirms more than it discovers. Most faults are found and fixed during K2 (section 7, measure 1).

## 2. Exit criteria

Stage 3 ends when all of these hold on the release candidate:

- no open blocker or major finding (section 8);
- every reference script of K2's benchmark passes, and so does every reproduction script that a finding added;
- the full regression of section 1 passes;
- the renderer gate (briefing, section 1) is met with the full chrome on the owner's machine, measured with
  PresentMon in the quick look at the heaviest row;
- the owner has the list of open minor findings and has decided on each one.

UX and release sign-off stay the owner's.

## 3. The two agents

### 3.1 The scenario writer

It lists, realistically, every scenario a user of the program meets.

- **The skeleton is K2's run 2.** Run 2's benchmark tasks and their reference scripts enter the catalogue unchanged,
  so run 2's solver flow is reused in stage 3 and is not rebuilt.
- **The other scenarios come from three sources:**
  - every row of the ADRs and build frameworks of the product lines, each giving at least one check;
  - the command table: every command in every context that offers it;
  - the six usable flows, Jumble on and off, the research panel, import and long use.
- **Scripts generate what can be generated.** The command-in-context checks and the row checks are produced by a
  script from the command table and the frameworks.
- **The model writes only the composed journeys:** how a real user chains things together, about 50 to 100 of them.
  One subagent writes them and a second one looks for gaps.
- Each catalogue entry names its source row, its preconditions, its steps or script, its expected result and where it
  runs (section 4).

### 3.2 The reproducer

It reproduces the scenarios at volume and looks for faults, at the lowest cost that reaches them.

- **Scripts first.** Every scenario that the shell's input injection can express runs as a window script on free
  GitHub-hosted Windows runners, in parallel shards, with no model cost.
- **Screenshots are screened cheaply.** A low-cost Gemini model screens screenshots in batches. Only the ones it
  flags go to a stronger model, a Claude subagent in the subscription.
- **Exploration only where scripts cannot reach.** Agents drive the window through the D03 driver's loop (the screen
  record in, input out), as in ADR-D03's runs. Few run in parallel, and a hard cap in code bounds them.
- **A finding counts only with a reproduction.** Every finding carries a script that reproduces it, or exact steps
  where no script can reach. This rule answers the false alarms of D03's runs, and the attached scripts make the next
  round's re-test almost free.

## 4. Where each part runs

| Place | What runs there | Notes |
| --- | --- | --- |
| The owner's machine | Everything that needs the GPU: the 4D views, real input, frame rate, long sessions and feel | Unattended overnight where possible. The owner starts it with one command. It is rehearsed first on a free runner |
| Free GitHub-hosted Windows runners | Chrome-only scenarios, in parallel shards | No GPU, so the core lane cannot draw the puzzle there. GitHub-hosted runners only |
| GCP | Overnight heavy headless suites only | Spot instances with `--max-run-duration`. Each run is put to the owner first |
| A paid GPU cloud machine | A fallback when one night on the owner's machine cannot finish | Only with the owner's approval first. It never replaces the owner-machine D3D12 and PresentMon gate |

After 15 December 2026 the owner works in the California time zone. A night run means the owner's night there.

## 5. The rounds

Each round is one night on the owner's machine plus one day of fixing in the cloud.

1. **Round 1, the full sweep.** The whole catalogue runs. Findings are deduplicated and graded, and the first batch
   is fixed.
2. **Round 2, regression and gap filling.** The failed items run again, with every scenario that touches a changed
   module and a random sample of the rest. The scenario writer adds scenarios for the blind spots that round 1 showed.
   The second batch is fixed.
3. **Round 3, confirmation.** The full regression of section 1 runs on the release candidate. The quick look at the
   frame rate runs on the owner's machine. It passes on the exit criteria of section 2.

## 6. Stop rules

- If round 3 still has a blocker, round 4 fixes and tests only the area that failed, and then the owner decides. This
  matches run 2's rule in K2: at most two fix-and-rerun loops, then the owner decides.
- No more rounds than that. Stage 3 is short, new findings drop quickly after round 2, and further runs mostly find
  faults of the test harness rather than of the program, as ADR-D03's runs showed.

## 7. Bug fixes: the seven measures

1. **Find faults in K2, not in stage 3.** The scenario catalogue and the reproduction scripts are written during K2.
   Free runners run the scripted part after each merge to main and the whole catalogue nightly, so most faults are
   fixed in K2 as they appear, and stage 3 mainly confirms.
2. **Reproduce first, then fix.** Each finding gets a failing script before any fix. The fix is done when that script
   passes, and the script joins the regression, so a later change that breaks it again is caught at once.
3. **Triage once a day.** Duplicates are merged and findings are graded. Stage 3 fixes blockers and majors only;
   minor findings go on a list, and the owner decides whether each is fixed.
4. **Fix in parallel.** Findings are grouped by module. Several worktree subagents work at once, each with exact
   files, its failing script and its constraints (`AGENTS.md` "Sprint rules", subagents). A change on a critical path
   gets the read that the sprint rules require before it merges. The integrator merges in batches.
5. **Time-box each fault.** When the same fault survives two fix attempts, an independent model diagnoses it afresh
   (`AGENTS.md` "Escalation", with a fresh Claude subagent or Gemini in the other model's place). Hard problems go to
   Fable.
6. **Freeze features.** Stage 3 adds no feature and no refactor. Each fix sits at the narrowest responsible layer.
7. **Use the owner's machine at night.** The owner's machine runs at night, the fixes are made in the cloud during
   the day, and the next night re-tests them.

## 8. Findings and severity

- One findings ledger, deduplicated, holds every finding with its scenario, build, reproduction and disposition.
- **Blocker:** a flow cannot finish, state is lost or corrupted, a frozen invariant or the human-solve boundary is
  broken, or a check passes something it must refuse.
- **Major:** a flow finishes only by a workaround, the screen states something false, or a key or command does
  something other than what it says.
- **Minor:** text, layout or look, with no wrong information.
- A finding without a reproduction is recorded as unconfirmed and is not fixed until it is reproduced.

## 9. Budget and caps

- Claude subagents run in the subscription, with no API.
- Gemini calls come from what `AGENTS.md` leaves beside the two formal solver-agent runs, about GBP 5 at the end of December 2026. Before round 1 the
  integrator reports the estimate once and sets a hard cap in code.
- Free GitHub-hosted runners cost nothing. GCP runs and any paid GPU machine are put to the owner first.
- Every paid run and every owner-machine command is rehearsed first on a free runner.

## 10. Evidence and privacy

- Results from free runners and headless suites are functional evidence only. Windows/DirectX, input, long-session and
  performance claims come only from the owner's machine.
- Gemini sees only screenshots from cloud runners of the public build, never from the owner's machine.
- Material from the owner's machine stays in the private record. The public ledger names only the build, the
  scenario and the script.
- Nothing from `work/loop-memory/`, no database, no private image and no key goes to Gemini or GCP.

## 11. Prepared during K2

- The scenario catalogue's first version, once K2's step 2 has fixed the benchmark.
- The generator scripts for the command-in-context and row checks.
- A sharded runner workflow for the scripted catalogue, built on the existing Windows capture and sitting workflows.
- The owner's night command, built on the device sitting's runner (`tools/perf/d03/sitting.py`).
- The Gemini screening script with its cap, and the ledger's format.

None of it takes time from K2's steps. It runs beside them.

## 12. The owner's part

- Start the night command on the owner's machine in each round.
- Decide on the list of minor findings.
- Approve any GCP run or paid GPU machine before it runs.
- Sign off the release candidate.
