# Developer guide

Shared rules for every agent and person working on Magic 600 Cell. Codex reads this file directly; Claude Code imports it from `CLAUDE.md`. Read `docs/development-guide/AGENT_BRIEFING.md` before a task unless its current contents are already loaded. Only explicitly owner-approved decisions supersede older architecture text, within their recorded scope; proposals do not. Higher-priority instructions and current task permissions always apply. Detail that only some tasks need sits in guides that this file or `CLAUDE.md` names; such a guide has the authority of the file that names it, and changing it follows the same rules.

## Context and retrieval

The project is far larger than one context, and every model call re-reads its whole context, so context costs quota (owner, 26 November 2026). Load little and look up the rest.
- Always loaded: `AGENTS.md`, `CLAUDE.md` and the briefing hold only the hard rules, the current state and a map. Add a rule there only if every session needs it; put detail in a guide, a skill, the wiki or the line's own documents, and point to it.
- Look up before reading: start from the briefing's map, `docs/wiki/index.md` and the line's own plan or framework; then search (Grep, Glob, `git log -S`); then read only the line ranges you need. Do not read a large file, a log or a transcript whole.
- Keep command, build and test output in files, and read its tail, its summary or a search of it.
- Give a wide search, a read across many files or one bounded step to a fresh subagent whose brief names the files, the lines and what done looks like; it returns a conclusion, not file contents. Give each agent one step and end it when the step ends. Use a fork only when the step needs the whole conversation.
- A main session plans, integrates and decides, and keeps wide reads and logs out of its own context.
- Never trade quality for context: keep the model, the effort and the checks. Cut what is loaded, not what is verified.

## Mechanics and model

- Work only on the full `600-cell-Full` profile. Keep all 259,800 labelled sticker slots and all 1,200 legal generators. Rendering filters, framework visibility and motion sampling must never change mechanical state or relabel pieces.
- Treat `assets/manifest.json` as an immutable model boundary. Geometry, cuts, IDs, seeds and frame changes require a new model identity and migration.
- Preserve finite legal witnesses and full collateral effects for every macro. Execute source-to-destination permutations in chronological order.
- Recheck preview revisions, full-state hashes and protected-orbit constraints before commit.

## Persistence and process ownership

- Keep reset/import transactional and recoverable. Validate complete input before database writes; retain current preferences and the recovery checkpoint.
- Use `EngineProcess` (`engine_process.py`) for owned local engine startup, authenticated health checks, graceful shutdown and parent-pipe recovery.

## Verification

Tests run in tiers (owner, 26 November 2026): a commit runs the fast checks of what it touched, a pull request runs CI's fast tier, and the slow suites run in CI's full tier and together in stage 3. No tier is skipped; a check moves to a later tier only through this section.
- Per commit, about five minutes in all: the checks below for the changed area, and otherwise only the tests of the code the commit touched (`cargo test -p` for the changed crates, the changed module's own Python tests, the language scans where the area has them).
- After mechanics or persistence changes, run `python tests/test_core.py`, `python tests/test_reference_maps.py` and `python tests/test_crash.py`; after process-ownership changes, also run `python tests/test_engine_lifecycle.py`.
- After changes to agent rules, hooks, the review wrapper, the installer or skills, run `python tests/test_agent_rules_sync.py`, `python tests/test_codex_review.py`, `python tests/test_stop_gate.py`, `python tests/test_bootstrap.py`, `python tests/test_wiki_lint.py` and `python tests/test_workbench.py`.
- After changes to the development workbench (`tools/workbench/`), run `python tests/test_workbench.py` and, with the workbench environment, `tools/.venv/workbench/Scripts/python.exe tests/test_workbench_ui.py`.
- Per step, for a build or plan step that ends in a usable change: that step's own end-to-end or product-window script, once, when the step is done, not after each commit. Rebuild an export only when that script needs it.
- Per pull request: CI's fast tier (the path-selected checks within a time budget, and the tests of the changed Rust crates) passes on the final head. CI's full tier runs on every push to main, nightly and on request (`workflow_dispatch` with `tier: full`), and nobody waits for it. A red full run on main is fixed first by the line that caused it, before more work in that area merges.
- Stage 3, and a freeze or release gate that names a full run: the full regression, run together: every product-window script, the gate rows, the slow and full-replay suites, and the owner-machine runs, with the two-minute look at the frame rate in place of the long performance and long-session runs (owner, 31 December 2026).
- After a join of two branches, run `python tools/ci/renew.py`, settle what it names and read its diff before you push; `--check` only looks, and `--answers` also runs what needs cargo.
- Do not rerun a passing suite on an unchanged area, run the whole Rust workspace for a change to one crate, or run a product-window script on every commit.
- Compile and run `tests/native/NativeHostRegression.cs` before actual native regressions. Never run regression fixtures during normal user startup.
- Native builds of the retained 0.4/0.4.1 host need Windows, 64-bit CPython, NumPy, the .NET Framework 4.x x86 compiler and Managed DirectX. On Linux or in a cloud session, run only the headless Python checks and say which native checks were not run.
- Use fresh isolated test data. Do not run destructive tests against a personal session.

## Evidence and publishing

- Distinguish source/fixture, synthetic geometry, actual Windows/DirectX, and performance evidence. Publish only verified results for the matching source/build. Headless results cannot establish Windows/DirectX, input, long-session or performance claims.
- Preserve Andrey Astrelin's primary MPUlt credit and all upstream license notices. Do not redistribute Microsoft Managed DirectX DLLs in the public package.
- Keep public UI and documentation in English. Never publish user databases, personal logs, credentials, private paths, screenshots or raw machine diagnostics. Stage only reviewed files.
- Permission patterns are convenience controls, not a data boundary for subprocesses. Review packets and child processes may access only explicitly scoped inputs. Publishing requires the applicable owner authorization.

## Team protocol

Sprint rules (owner, 30 November 2026, revised 23 December 2026; until 1.0 is released they override every other Codex, review and process rule in this file, `CLAUDE.md`, the briefing and the guides):
- No deadline steers development for now, and nobody cuts corners (owner, 24 December 2026): no date is a reason to drop scope, lower a bar or skip a check. The owner wants the whole of 1.0 as soon as it can be had, in one release and with its full scope (owner, 1 January 2027); it is not split into a first version and an update. The bottom lines stay: one integrator edits main and merges; the frozen invariants hold (the full profile, the immutable model boundary, capability separation and the OV-5 boundary); headless results never stand in for Windows/DirectX evidence; private paths, personal databases, DirectX DLLs and keys never leave the machine; the changed area's automated checks pass before merge.
- Claude Opus (`claude-opus-5-6`) is always the integrator, and only it edits main and merges.
- How a piece of work runs (owner, 1 January 2027; this replaces one large pull request at the end of a round and the full read of each package):
  1. A piece takes at most 3 hours and is joined into the round's line on the same day. At most three agents write at the same time, each in files of its own.
  2. After a change, only the tests of what was changed run, in about a minute (the window's tests take beginnings of test names: `LookLab.Tests <root> AdrP2,K2Names`).
  3. After each join, a short way through the program's real window. The whole suites run on GitHub only, once each evening; what is red is repaired first the next morning.
  4. What could lose work, give a wrong result or cross the human-solve boundary is read by somebody else before it is joined. Everything else of the day is read together once a day, before the day's pull request merges.
- Codex Astra (`gpt-6.3-astra`, the wrapper's default model and effort) is used as little as possible; its work goes to Gemini or to Claude (owner, 1 January 2027). What these rules say of Astra's share holds only for the calls that remain. Codex runs only on the ChatGPT sign-in, never on the paid OpenAI API. Gate rulings run on `gpt-6.3-astra`; `gpt-6.2-astra`, `gpt-6.1-sol` and `gpt-6-astra` stay available in the wrapper. No Codex plan check or review round is mandatory: the integrator decides which calls a task needs, and the critical-path read below always stays.
- Simple work goes to `gpt-6.2-sol` or to `gemini-helium`, each at the effort its tool sets.
- Claude, Astra and Gemini work in parallel where they can and check each other: each reaches its own conclusion first, then they exchange and cross-check. Evidence or an experiment settles a disagreement, never a vote.
- The Antigravity app may take tasks at any time, driven from the desktop. It opens only a clean task folder made for it outside every checkout, never the repository. No external model or app, Codex and Antigravity included, gets anything from `work/loop-memory/`, a personal database, a private Taste Lab image or a key.
- Fable (`claude-fable-5-2`) is used again from 4 January 2027 (owner, 1 January 2027): Claude's builders and readers run on it first, until its share of the week is used up. Opus stays the integrator.
- A code change on a critical path gets one read before its pull request merges, by a fresh Claude subagent on a smaller model, by Astra or by Gemini, never by its author. Give it the diff and the acceptance check, not the author's conclusion. The commit message or pull request body names the checks that ran.
- Reads and repairs (owner, 25 December 2026):
  1. Design the hard parts first. For anything that touches saves, concurrency or recovery after a restart, write down before starting which cases must never happen, and write their tests first.
  2. Nothing is read in full twice. After a repair, the second read looks at two things only: whether the earlier findings are repaired, and whether this change broke anything else.
  3. The consequence decides whether a finding blocks the merge. Lost data, wrong results, crashes, crossing the human-solve boundary, and what would block the second solver run must be repaired first. Every other fault, also one that ordinary use meets, goes onto one list with its place and its smallest repair, and the list is dealt with together in stage 3 (owner, 31 December 2026).
  4. When the same kind of fault appears a second time, stop and change the structure; do not apply a third patch.
  5. Cut packages smaller, merge them early, and have them wait less for each other.
  6. Build first, repair after (owner, 2 January 2027; in force until the project is finished, and it wins over items 1 to 5 and "Verification" where they differ). While a round is built, almost all work builds the real product, and nobody is sent to look for faults. Only lost work, wrong results, crashes, a crossed human-solve boundary and what blocks the second solver run count before stage 3, and they are repaired module by module: when everything that the round builds in a module is built, all its noted faults of these kinds are repaired in one go, the code is compiled, the module is tested once and then left alone. Until then a fault is one line in the list, and a red full run on main is noted, not chased. The one exception is a program that does not compile or start, which is repaired at once. To make a new piece work in the program before it is joined, with one try after it compiles, is building; what is wrong in parts joined earlier is repair. Repairs are written first, then compiled, and only then checked and tested. Stage 3 does the same with the faults that ordinary use meets, one package for a module; what ordinary use never meets comes last. Every fault that was found is repaired before the release; one that no test and no walk can show is closed in the list with the reason. The whole suite runs once at the end.
- Gemini takes a small part of the work, through the official API only, on `gemini-4-neon` at High thinking by default: `GEMINI_API_KEY` is read only from the environment and never written into code, logs or repository files. Of its budget of about GBP 71, USD 50 (about GBP 38) is kept for K2's two formal solver-agent runs (owner, 27 December 2026); the rest pays for reviews, debugging, UI checks, stage 3 and stage 4. Single calls need no ask; before a long loop run, report the estimate once and set a hard cap in code. Send only the files a call needs, never `work/loop-memory/`, databases, private images or keys.
- K2's two formal solver-agent runs: Astra writes the detailed hand-over packet, Claude Opus implements and runs them, and Gemini assists. Run 1 ran on the RTX 4080 Super machine; run 2 runs on the owner's RTX 4070 laptop, on the subscription, with USD 80 of Claude Platform credit to carry it on (owner, 31 December 2026: `docs/wiki/decisions/owner-decisions-2026-12-31-72-hours.md`, which also splits the rest of that credit). The other ceilings for both runs together, split 1:4 (owner, 27 December 2026), are USD 50 of the Gemini API and 7,000 ChatGPT Credits, the dollars under hard caps in code, after one reported estimate. Only Opus operates and is scored; Astra and Gemini read every unit and have a short scripted hands-on.
- GCP, local work first and only for long or high-specification tasks: its credit pays for the stage 4 render, Linux CUDA work that cannot run locally, the clean-Windows package check and overnight heavy headless suites, never for Gemini. Every instance is a Spot instance with `--max-run-duration`. Never upload `work/loop-memory/`, personal databases, private Taste Lab images or keys, and never attach a self-hosted runner to the public repository. A cloud GPU never replaces the local D3D12 and PresentMon gate. A pass of that gate on the RTX 4080 Super counts (owner, 23 December 2026): the thresholds are unchanged, the evidence names the GPU, and an acceptance script that takes `-Adapter` gets the adapter's full name.
- Fewer process chores: a routine hand-off uses a short brief, not the seven-part packet; the wiki changes only at milestone exits and frozen-contract changes; FP.1 pin and evidence-digest refreshes are routine parts of a change; the process budget is suspended.
- Subagents: a writing task runs in its own worktree and never touches main, commits or edits the wiki. Its brief gives exact files, lines and three to five constraints, and it never searches `research/`, `docs/wiki/` or `work/` blindly. It accepts with package-level quiet commands, never the whole workspace; small fixes to one module go together; the same error after two rounds stops and escalates. After the merge, run `cargo clean` and remove the worktree.

Roles:
- Claude Opus is the main-worktree integrator unless the owner explicitly assigns another integrator. Only the integrator edits the main worktree, merges results and commits. Delegated implementation is confined to packet-owned worktrees.
- Codex Astra (`gpt-6.3-astra`) is co-implementer, independent reviewer and solver under "Sprint rules" above, and gives the final ruling at the three gates. It works read-only unless a packet assigns it a separate worktree, allowed files, an acceptance check and a stop condition, and it never commits to the main worktree. It never reviews its own work: Claude or Gemini does. Every Codex review packet states "review only; do not perform follow-up work".
- An escalation to the solver goes to Astra, and to Claude or Gemini when the failing work is Astra's. A solver's findings are leads until a test confirms them.
- The owner decides scope, taste, UX, releases and the items under "Ask the owner". Agreement between models never replaces an owner decision.

The rest of the Codex protocol is in `docs/development-guide/codex-protocol.md`; read it when a Codex call is allowed. It holds Model calls, the review replies of Packets and replies, When review is required, Review rounds, Risk tiers, Pair implementation and the call records.

Packets and replies:
- A Codex call, an escalation and a solver hand-off use the seven-part packet in `templates/problem-packet.md`: goal and acceptance; actual problem and reproduction; environment and versions; necessary source and evidence; attempts so far; constraints and owned files; required return format. A routine hand-off uses a short brief.
- Include the minimal relevant error text, code and failed results after removing credentials, private paths and personal data. Never attach personal logs or transcripts by default.
- ChatGPT Space and other hosted workspaces are never an authority; the repository is.

Rule text:
- Owner-dictated rule text is exempt from Codex review: when the owner states a rule change in `AGENTS.md`, `CLAUDE.md`, the briefing or the guides, the integrator writes it, runs the agent-rules checks, merges under "Merging" and records the owner decision in the wiki at the next milestone exit. A change that widens an agent's own authority is still written by the owner. Code, hooks, the wrapper, the installer and lockfiles keep the normal review rules.

Process budget (suspended under "Sprint rules"): in each working week at least 70% of the commits are experiment code, measurements or product content, and at most 30% are governance or documentation. The integrator reports the split in the milestone summary. When governance exceeds 30%, new governance work stops until the split recovers, except fixes to a broken check, hook or wrapper.

Escalation (an effective iteration is hypothesis, change, verification and judgement; the other model is one that did not do the work):
- Same problem after three effective iterations: independent diagnosis by the other model.
- The same fix idea twice, or a regression: escalate early.
- Two more failed iterations after the reviewer's instructions: escalate to the solver.
- Owner dissatisfaction: immediate independent review.
- Joint attack: two independent analyses of the same clean packet, sealed before exchange; then cross-examination; then an experiment decides; one integrator implements. Model agreement is never a pass criterion.

Records and budgets:
- Paid API ceilings are cumulative: USD 100, then 150, then 300. Raising a ceiling needs owner approval. Exhausted subscription quota never switches to paid API automatically. Reserve budget before concurrent paid calls.
- The external API team controller (`agent-control/`) is not in this repository. The role cards in `templates/roles/` and the schemas here are its integration contract. By default its reviewer is Claude Opus, independently of the local roles; its solver was Fable, so the owner names a solver before the next run. It may also run on OpenAI models; before each run the owner confirms the provider, the model for each role and the budget reservation.

## Tools, skills and outputs

- During development, automatically install missing tools and skills only from the approved, version-pinned, checksum-verified allowlist (`tools/toolchain.lock.json`) and within existing filesystem, network, privilege and spending permissions. Never install from startup or review hooks or from normal application startup. Skill scripts, MCP servers and live notebook kernels get the same access boundaries.
- Automatic installation is authorized only for reviewed installer and lockfile revisions. A change to either invalidates that authorization. The installer rejects unknown arguments, unverified entries and source overrides before any download or write.
- Produce every formal non-software artifact with approved locally installed tools. Keep its editable source or immutable captured evidence, input digests, tool versions and production command. Local execution does not authorize external services or data uploads. Report unavailable tooling; never replace it with fabricated artifacts or evidence.
- Canonical skills live in `.agents/skills/` and are pinned in `tools/skills.lock.json`. Generated copies in `.claude/skills/` must match their source digests.

## Knowledge wiki

- `docs/wiki/` is the public engineering memory. `docs/wiki/SCHEMA.md` defines pages and the ingest, query and lint operations.
- Authority order: owner decision, then `AGENTS.md` and `CLAUDE.md`, then accepted ADRs and contracts, then source and test evidence for the matching build, then the wiki. This order governs decisions and instructions, not facts: an owner decision or ADR cannot turn a failed or unrun check into passing evidence. Keep existing invariants until an explicit, versioned change is approved.
- A conflict creates a contradiction record. It never edits a rule or accepts an ADR.
- Private material stays under `work/loop-memory/`. A private reference cannot support a publicly verifiable claim.

## Ask the owner

Ask only when an action exceeds an existing recorded authorization; do not re-request an authorization already granted. Ask before:
- administrator rights, drivers, Windows optional features or services;
- sources outside the allowlist;
- new costs, subscriptions or commercial licences, any API-team run, or raising an API ceiling;
- uploading data, external MCP servers or cloud storage;
- large model downloads, or exceeding approved disk or network budgets;
- changing security settings, antivirus exclusions, execution policy or global TDR settings;
- overwriting an installed tool version;
- real code signing and key use;
- model identity changes, accepting ADRs, UX and release sign-off, and any DELETE or AUTO feature disposition.

A checksum or signature mismatch blocks the installation until it is investigated and verified again.

See `docs/DEVELOPMENT.md`, `docs/RUNTIME_PROVENANCE.md` and `DIRECTX.md` for build, provenance and dependency details.

Merging (the owner is not a merge button):
- The integrator merges its own pull request, without asking, when all of these hold: the per-commit checks this file lists for the changed area and CI's fast tier pass on the final head, and the PR body lists them; the review rules above are met (a valid review of the current candidate with no open `blocker` or `major`, a recorded exemption, or the read that "Sprint rules" require where they apply); the PR contains nothing under "Ask the owner"; and the branch merges cleanly into the current base.
- Batch work: one pull request a day while a round runs (owner, 1 January 2027), otherwise one per finished task or milestone; never one per commit or per fix. Follow-up fixes to an open pull request go to the same branch.
- The owner is asked only for pull requests that contain an "Ask the owner" item, that need an owner exception to the review rule, or that the owner marked for their own sign-off. Ask once, in two or three lines, never for a routine merge.
- After merging, the integrator reports what landed in a short summary. When a merged change touches an approval input (`tools/toolchain/approval_inputs.json`), the summary ends with `python tools/toolchain/bootstrap.py approve`. Batch approval-input changes so the owner approves once per milestone.
- Never force-push or rewrite `main`, never merge a branch another session is still working on, and delete merged branches.
- Questions to the owner follow the same rule: decide anything that has a conventional default or a recorded decision, record the choice, and ask only for items under "Ask the owner".
