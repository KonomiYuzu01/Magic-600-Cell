# Agent briefing

Operational briefing for every agent session. Claude Code loads it through `CLAUDE.md`; Codex is pointed here by `AGENTS.md`; the review wrapper sends reviewers its digest. Rules live in `AGENTS.md`; this file says where the project stands and how to act on it. People should read `HUMAN_GUIDE.md` instead.

Current phase: stage 2, K2 not started: it waits for the owner's reduced Taste Lab selection (owner, 9 December 2026). Frozen: the language product (LP6, `6cs-1` and `c600-ir-1`), ADR-D01, ADR-D02 and ADR-D03. No 0.4.1 release.

## 1. Where the project stands

- **0.4** is released (19 September 2026). Its package, provenance and hashes are frozen.
- **No 0.4.1 release** (owner decision, 1 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-01.md`). The 0.4 line ends with 0.4. Step 1 (reproducible identity and harness) and the B4-12 harness, fixture builder and probe are merged for reuse; steps 2 to 7 are cancelled. Start no 0.4 performance or release work.
- The development workbench (built during 0.4.1) is the local project monitor for 1.0 work: all sessions with summaries, a live view with access to every tool, owner notes to running sessions, work boards and always-visible progress. Scope and boundaries: `docs/wiki/decisions/development-workbench.md`.
- The 0.4.1 screening findings (`docs/progress/0.4.1/screening-findings.md`) are 1.0 requirements and tests. The migration path is re-planned in 2.0; its invariants are in section 2.
- **Settled so far.** The language is 600 Cell Script (`.6cs`). The engine, the session store, the command layer and the interpreter's host are in Rust; the language runs on route RT1, its own interpreter over the typed IR; a program either reads state or prepares previews (LQ8, LQ9, LQ21). ADR-L01 to ADR-L12 are accepted, and the language architecture and the migration format are frozen (LP1, 15 November 2026). The syntax is candidate A, braces (LQ13), and it froze with the IR as `6cs-1` and `c600-ir-1` on 6 December 2026 (`docs/wiki/decisions/owner-decisions-2026-12-06-ir-freeze.md`). The renderer is selected (`docs/wiki/decisions/renderer-freeze.md`). LP2 to LP6 have exited; at LP6's exit the language product froze (owner, 6 December 2026: `docs/wiki/decisions/owner-decisions-2026-12-06-lp6-freeze.md`). ADR-D01, the design system, is accepted at revision 6 as UI/UX freeze round 1, and where it conflicts with a frozen clause, ADR-D01 wins. LQ2's option set is BS2, with policy table version 1 as overlay OV-5, which LP6 implemented; the tool hosts keep the interim reading until K2 installs version 1 there.
- **Lines in force.** ADR-D02 (the Jumble and research shell) froze on 1 December 2026; its twelve open blockers and majors go to K2 (`docs/wiki/decisions/owner-decisions-2026-12-01-d02-freeze.md`). ADR-D03 (the complete canvas and UI/UX shell on sample data) was accepted and frozen on 9 December 2026, with its solve-test catch rate below the bar as an owner exception; its device sitting stays open and runs before K2's wiring, and its open rows R1 to R10 go to K2's wiring round 1 (`docs/wiki/decisions/owner-decisions-2026-12-09-d03-acceptance.md`). The six render-core interface changes of ADR-D03 section 9 are accepted under PHS.52 and built in K2, each measured by the full frame-rate gate on the owner's machine (`docs/wiki/decisions/owner-decisions-2026-12-09-k2-render-core.md`). K2's wiring rounds 1 and 2 wire stage 2's six usable flows, the log and document flow included, to the backend. The design and art line uses no API until the owner says so. A5's API spend passed the USD 150 ceiling with the owner's approval, under a Console limit of USD 200.
- **History.** How each of these was decided, with a link to every owner decision, is in `docs/development-guide/briefing-history.md`. Read the item a task touches.
- **The road to 1.0** (owner, 26 November 2026: `docs/wiki/decisions/owner-decisions-2026-11-26-release-order.md`; 30 November 2026: `AGENTS.md` "Sprint rules"; 7 December 2026: `docs/progress/1.0/k2-plan.md`). 1.0 is released before 20 December 2026; plan from the measured pace, not from the plans' agent-day estimates. What remains, in order:
  - The owner's reduced Taste Lab selection. K2 waits for it, and no K2 work starts before then; the questions put to the owner on 7 December 2026 stay open for K2's opening card (`docs/wiki/decisions/owner-decisions-2026-12-09-k2-waits-for-taste-lab.md`).
  - K2: wiring round 1, solver-agent run 1, art and refinement (the largest step, including the fine work that freeze rounds 3 and 4 held for after stage 2), wiring round 2, an entry gate and a rehearsal, then run 2, which must pass the first time. Each K2 line gets a full A1 to A4, and both formal runs run on the owner's machine. Nexus cards are out of the program (`docs/wiki/decisions/owner-decisions-2026-12-01-nexus-cards.md`).
  - The promotion line is planned and its tools are installed; stage 2 then freezes with the program's first version.
  - Stage 3 runs only the full-volume acceptance and bug fixes. Stage 4 makes the complete promotional film, then packages, overhauls the GitHub home page and releases.
  - December's API budget may be used; the cumulative ceiling's USD 300 step is still the owner's to set. The research line's G0 stays an open question.
- The renderer is S-A2, selected under the gate on 16 November 2026 (`docs/wiki/decisions/renderer-freeze.md`; candidates in `docs/wiki/decisions/renderer-candidates.md`), and changes to the render core are measured against that gate: all 259,800 sticker slots at full detail with the most complex animation at an average of at least 30 fps and a 99th-percentile frame time of at most 33.3 ms (PresentMon, native resolution, no frame generation) on the owner's RTX 4070 Laptop GPU (8 GB, peak VRAM at most about 7 GB). NVIDIA-specific features are optional, off by default and never on the correctness path or the day-7 critical path.

## 2. Owner decisions in force (2026-09-29)

Full record: `docs/wiki/decisions/owner-decisions-2026-09-29.md`.

- 1.0 does not inherit the 0.4 runtime; its engine is Rust (LQ8). The mathematical contract, protection rules and model identity stay binding.
- Not everything is Rust: Godot and Blender are in scope. Direct3D 12 is the base of the dedicated renderer and must be testable.
- User data migrates one way into 1.0. With no 0.4.1 release, the owner chose path B (2 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-02-migration.md`): a 1.0 importer reads a locked copy of the 0.4 database; design in `docs/progress/1.0/migration-exporter-proposal.md`. The invariants stay: copy the database under the session lock, never modify the original session directory, never open a user database with `immutable=1` (it misses WAL-only commits).
- Several visual themes share one design language and users can tune them (owner decision, 2 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-02.md`). Subtitles are undecided; do not assume English-only subtitles.
- Design decisions for 1.0 (owner, 2 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-02-design.md`; details in charter section 5): small in-place content rewards at three occasions, never modal; one encoding grammar with a relationship strip, intuitive and with its mathematical grammar defined and proved in the theory book; two authored theme families with three scene looks each; annotated references and nexus cards (nexus cards ruled out of the program on 1 December 2026); competence checks plus local in-situ metrics, soft key disclosure; Global and Local visible together and linked (the limit to these two views was lifted on 6 November 2026); one entry with a practice copy; an engineer's demonstrated finding affecting work or correctness goes first, otherwise the core workflow decides; trial text budgets about 20/50/80 words per screen by context; sound only after a G5 audition and an owner decision.
- Scope (owner, 2 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-02-scope.md`; 22 November 2026: `docs/wiki/decisions/owner-decisions-2026-11-22-design-art-path.md`): design is the core of 1.0, and sound, motion and icons are not cut. The mathematical-language work is reduced: the theory book covers only what the 1.0 UI shows, with proofs only where its correctness relies on them. The language and what the research needs of it are in scope, and design follows the language. The owner alone takes G1 to G6 (owner, 3 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-03.md`).
- Human-solve boundary (owner decision, 2 October 2026): tools may track, analyse, check, protect and reuse the solver's own macros and aid the view; setup search for a target the solver names is allowed; the program never chooses or outputs a solving macro by itself, never executes without the solver's action and never solves automatically. A tool a solver develops themselves, through the built-in base tools and while understanding its principle, that assists solving does not count as the program outputting a solution (owner, 3 November 2026); its exact boundary was set on 6 December 2026 (`docs/wiki/decisions/owner-decisions-2026-12-06-solving-aid-boundary.md`): own tools on the base tier may search and rank, their results reach the puzzle only as previews the solver commits, and the built-in tools keep this boundary. 1.0 is built backward from orbit-first block building (`docs/progress/1.0/solving-workflow.md`).
- The stage 2.0 charter is signed and binding (owner, 3 October 2026). A Windows CI job runs the headless checks; its pass is not Windows/DirectX evidence.
- Windows first; macOS and Linux versions come after 1.0 (owner decision, 2 October 2026). Keep the engine, session store, command layer and view model free of Windows-only code; put Windows code behind narrow platform interfaces; write shaders once in portable HLSL; keep a small renderer backend interface; add no Windows-only dependency outside the platform layer without a recorded reason and replacement path. No macOS or Linux product build, test or release in 1.0; the platform-independent layers and the differential oracle still run headless on Linux, as cloud sessions do.
- Jumbling (owner, 9 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-09-jumbling.md`): no fudged variant. Rigid jumbling of the retained geometry enters 1.0 as an independent puzzle with its own model identity and as a Jumble feature, which reopens the charter's mathematical contract for that puzzle only. 600-cell-Full and its contract are unchanged. Plan: `docs/progress/1.0/jumbling-plan.md`. The twist menu is an owner sign-off at the 2.5 freeze. The human-solve boundary applies unchanged except at one point (owner, 17 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-17-repair-pairs.md`): in the three-twist repair of the jumbled puzzle's descent, at a cap the solver names, the program may list the pairs (x, d) whose repair lowers N, each with its y and z, in a neutral order without ranking, and the solver picks one.
- Design table (owner, 22 October 2026: `docs/wiki/decisions/owner-decisions-2026-10-22-dt-m1.md`): DT-J1 and DT-M1 are settled with every recommended option, the other options kept on record, and DT-J2 to DT-J4 were settled at ADR-D02's A4. The design line's K2 work, with the front-end designer and the interaction artist, opens with K2 under the K2 plan, after the owner's reduced Taste Lab selection.
- Superseded in `docs/architecture/1.0/10_V1_ARCHITECTURE.md`: line 13 (B4-12 deferred to 1.0), line 29 (English-only subtitles), line 45 (unspecified 1.0 behaviour inherits 0.4 contracts), lines 102 and 108 (reuse of the Python engine and the 0.4 process split as the 1.0 runtime), lines 115 and 746 (egui/wgpu as the chosen stack), line 786 (Qt only as a fallback). Line 806 still holds: its PERF packages are candidates, not authorizations. Mathematical and protection invariants in that document remain in force.

## 3. Critical paths

Under `AGENTS.md` "Sprint rules" (owner, 30 November 2026) a code change here gets one read before its pull request merges, by a fresh Claude subagent on a smaller model or by Gemini. The machine-readable list is `tools/agents/critical_paths.json`; the Stop hook that reads it stays unregistered.

- `core.py`, `session.py`, `session_lock.py`, `log_io.py`, `engine_process.py`, `server.py`
- `work/experiments/magic600-04/adapter.py`
- `assets/manifest.json`, model and protection logic, the migration schema, `schemas/*`
- `AGENTS.md`, `CLAUDE.md`, `docs/development-guide/codex-protocol.md`, `docs/development-guide/claude-session-operations.md`, `.claude/settings.json`, `.claude/hooks/*`
- `tools/agents/*`, `tools/toolchain/*`, `tools/toolchain.lock.json`, `tools/skills.lock.json`, `tools/skills/*`, `tools/repo_digest.py`
- `tools/workbench/statusline.py` (Claude Code runs it in every session)
- `rust/*`, `renderer/*` (the 1.0 code: every file in both trees)

## 4. Repository map

| Path | What it is |
| --- | --- |
| root `core.py`, `session.py`, `log_io.py`, `server.py`, `engine_process.py`, `native/`, `assets/` | Shared 0.4 backend, retained renderer and full mechanical model |
| `work/experiments/magic600-04/` | The 0.4 workspace: engine entry, native launch, packaging, adapter (`Workbench`) |
| `research/` | Mathematics and engineering reports |
| `docs/architecture/1.0/` | 1.0-A3 proposal, partly superseded (section 2) |
| `docs/wiki/` | Public engineering memory (`SCHEMA.md`, `index.md`, `log.md`) |
| `docs/development-guide/` | This briefing, the human guide and the guides loaded on demand: the Codex protocol, Claude session operations (machine cleanup, hooks) and the briefing history |
| `.agents/skills/` | Canonical skills; `.claude/skills/` holds generated copies |
| `tools/` | Review wrapper, toolchain installer, skills sync, wiki lint |
| `tools/workbench/` | Development workbench (Qt Quick app, brief CLI, status line); reporting hook in `.claude/hooks/report_event.py` |
| `templates/`, `schemas/` | Problem packet, API-team role cards, review and ledger schemas |
| `work/loop-memory/`, `work/reviews/` | Private ledgers, raw material, review outputs (ignored by Git) |

Native build: a clean checkout builds with the pinned engine environment (`tools/.venv/engine`, CPython 3.14.7 and NumPy 2.3.5); the recipe is in `docs/DEVELOPMENT.md`, and build identity v2 is described in `docs/wiki/concepts/build-identity-v2.md`. `work/experiments/magic600-04/print_identity.py` prints the identity without compiling.

## 5. Change type and required checks

| Change | Run |
| --- | --- |
| Mechanics or persistence | `python tests/test_core.py`, `python tests/test_reference_maps.py`, `python tests/test_crash.py` |
| Process ownership | the above plus `python tests/test_engine_lifecycle.py` |
| Native host | compile and run `tests/native/NativeHostRegression.cs` (Windows only) |
| Agent rules, hooks, wrapper, installer, skills | `python tests/test_agent_rules_sync.py`, `python tests/test_codex_review.py`, `python tests/test_stop_gate.py`, `python tests/test_bootstrap.py`, `python tests/test_workbench.py` |
| Development workbench | `python tests/test_workbench.py`; with the workbench environment `tools/.venv/workbench/Scripts/python.exe tests/test_workbench_ui.py` |
| Wiki | `python tools/wiki/lint.py` and `python tests/test_wiki_lint.py` |
| Skills | `python tools/skills/sync.py --check` |

These are the per-commit checks; CI's fast tier runs on each pull request, and the full regression runs in CI's full tier and in stage 3 (`AGENTS.md` "Verification"). In a Linux or cloud session, run only headless checks and list the Windows checks that were not run.

## 6. Team protocol quick reference

- Sprint rules (owner, 30 November 2026; `AGENTS.md`): Codex reviews only large content, once per item; Claude implements; a critical-path code change gets one read per pull request by a fresh smaller Claude subagent or Gemini; Gemini works within its pools and GCP takes heavy runs; escalations and joint attacks go to the Fable solver and a fresh Claude subagent.
- Gate rulings: `--model gpt-6-astra` or `--model gpt-6.2-astra` (owner, 30 November 2026), each with `--effort ultra --gate day7-go-no-go|migration-format-freeze|architecture-freeze`. Every other Codex command, model, tier and round limit: `docs/development-guide/codex-protocol.md` "Quick reference".
- Claude subscription is Ultra. Keep reviews small. When usage runs low, record progress and stop; never switch models to keep writing code.

## 7. Tools quick reference

- `python tools/toolchain/bootstrap.py check | doctor | install <id> | install --profile <p> | install-skill <id>`
- Profiles: `planning`, `native-performance`, `workbench`, `tastelab`, `renderer-spike`, `media`, `release`, `api`, `optional`, `design` (`tools/toolchain.lock.json`).
- winget entries are unverified until the owner runs `bootstrap.py pin <id>` on Windows; a pin changes the lockfile and returns installs to ask-first until the owner runs `bootstrap.py approve` again.
- Local output tools: Mermaid CLI (`tools/node/mermaid-cli/node_modules/.bin/mmdc`), Marp CLI (`tools/node/marp-cli/node_modules/.bin/marp`), marimo (`tools/.venv/planning`), draw.io, Typst, Blender, FFmpeg.
- Skills: `codex-dialogue`, `wiki`, `toolchain`, `marimo-pair`, and the owner's `investigate-first`, `lean-build`, `migration`, `safe-refactor`, `surgical-patch`, `verify-and-stop`.

## 8. Wiki quick reference

- Read `docs/wiki/index.md` first. Page front matter, claim format and log format: `docs/wiki/SCHEMA.md`.
- Log heading: `## [YYYY-MM-DD] op | title`.
- Authority: owner decision > `AGENTS.md`/`CLAUDE.md` > accepted ADRs and contracts > matching source and test evidence > wiki.

## 9. Hard don'ts

- Do not change model identity, cuts, IDs, seeds or frames without a new model identity and migration.
- Do not run destructive tests against a personal session, and never touch the owner's session directory.
- Do not publish user databases, personal logs, credentials, private paths, screenshots or raw diagnostics.
- Do not claim Windows/DirectX, input, long-session or performance results from headless runs.
- Do not install from hooks or at application startup; do not install anything outside the verified allowlist.
- Do not call `codex exec` directly for project work, rely on inherited model defaults, or use `resume`.
- Do not merge a code change on a critical path without the read that the sprint rules require, or an explicit owner exception.
- Do not redistribute Microsoft Managed DirectX DLLs.
