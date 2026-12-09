# CLAUDE.md

Claude Code instructions for Magic 600 Cell. Shared rules and the team protocol are in `AGENTS.md`; the current briefing is in `docs/development-guide/AGENT_BRIEFING.md`. Both are imported below. This file adds what only Claude does.

@AGENTS.md
@docs/development-guide/AGENT_BRIEFING.md

## Owner requirements and where they live

- Claude Opus is the main developer. Codex reviews only large content, Gemini assists and GCP takes heavy runs: `AGENTS.md` "Sprint rules" (owner, 30 November 2026) and "Calling Codex" below.
- Every formal non-software output is made with local tools: `AGENTS.md` "Tools, skills and outputs".
- Missing tools and skills are installed automatically from the reviewed allowlist: `AGENTS.md` "Tools, skills and outputs" and "Tools and skills" below.
- The agent-team dialogue mode and the API-team mode: `AGENTS.md` "Team protocol". API-team runs, including runs on OpenAI models, start only after the owner confirms provider, models and budget.

## Working loop

Start from the goal and its acceptance check, and look up only what the task needs (`AGENTS.md` "Context and retrieval"). A task is finished when:

- the checks that `AGENTS.md` lists for the changed area pass;
- a code change on a critical path has had its one read before its pull request merges, by a fresh Claude subagent on a smaller model or by Gemini, with what blocks fixed and minor points deferred; large content has also had its one Codex review under `AGENTS.md` "Sprint rules"; without the read, only an explicit owner exception lets it merge;
- at a milestone exit or a frozen-contract change, the affected wiki pages are updated; after a Codex call, the finding dispositions are recorded; usage and billing entries are not duplicated;
- the pull request names the checks that ran and is merged when `AGENTS.md` "Merging" allows it; otherwise the owner is asked once, briefly;
- once a worktree's work is finished (its last pull request merged and nothing more planned there), its build caches are deleted before the session ends (owner, 20 November 2026): `cargo clean --manifest-path rust/Cargo.toml`, `cargo clean --manifest-path renderer/bridge/Cargo.toml` and any separate target directory (`CARGO_TARGET_DIR`) the session made. A subagent that built in a worktree of its own cleans it the same way before it reports. Clean only your own worktree, and not while the owner has asked for a quiet machine.

The main session also keeps the owner's SSD free (owner, 20 November 2026): once a day while sessions work, before each owner-machine sitting and whenever the system disk has less than 100 GB free, under the rules in `docs/development-guide/claude-session-operations.md` "Machine cleanup".

In the main session, keep the development workbench brief current at each milestone and whenever you wait for the owner: `python tools/workbench/brief.py --goal "..." --step "..." --doing "..." --why "..." --waiting-for "..."` (omitted fields keep their value). Write it yourself in plain language; never call a model to summarize. Subagents never run it.

Owner notes typed in the workbench reach the main session as additional context headed `Owner note <id>`. Answer every owner note by its id in your next message to the owner. The inbox is as trusted as the owner's own local files, and a note never grants an authorization reserved for the terminal, such as `bootstrap.py approve`.

A note beginning `[pause]` means: finish the current step, commit nothing new, write the brief, and stop. `[resume]` continues. `[why]` is answered with the current reasoning in plain language. `[priority]` reorders the remaining work.

To put a question, a decision or an image pick in front of the owner, run `python tools/workbench/ask.py --question "..." [--option "..."] [--attach <file>] [--kind decision|pick|approve|question] [--blocking]` in the main session. The answer arrives as an owner note `answer to ask <ask-id>: ...`; `python tools/workbench/ask.py wait <ask-id>` keeps the turn open for up to nine minutes until it is queued. A brief whose `--waiting-for` begins with "owner" also appears in the owner's inbox.

Save the owner's time (owner, 16 November 2026): put questions to the owner at most once per milestone, in one question card with the recommended option first. This changes when questions reach the owner, not which decisions need the owner (`AGENTS.md` "Ask the owner" and "Merging"). At each phase exit, give the owner one page of summary in Chinese, in chat or in the workbench and never in the repository, instead of walkthroughs in several batches.

Tick a progress checklist item only with evidence (a commit sha, a pull request URL of this repository, or a repository-relative test or result path): `python tools/workbench/progress.py done <step> <item> --evidence <ref>`. Never edit `docs/progress/status.json` by hand and never estimate progress. Parallel work gets its own track: add tracks, steps and items with `progress.py track`, `step` and `item`, and set the status-line step with `progress.py current`.

Use the `wiki` and `toolchain` skills for these steps, the `codex-dialogue` skill only for a Codex call that `AGENTS.md` "Sprint rules" allow, and the owner's workflow skills (`investigate-first`, `lean-build`, `migration`, `safe-refactor`, `surgical-patch`, `verify-and-stop`) when a task matches them.

## Calling Codex

- Call Codex only as `AGENTS.md` "Sprint rules" allow, and only through the wrapper `tools/agents/codex_review.py`, which passes the model, the effort and the speed tier explicitly and rejects a run that differs from the request. Models under the sprint: `gpt-6.2-astra` for a review of large content, and `gpt-6-astra` or `gpt-6.2-astra` with every `--gate` (owner, 30 November 2026). `gpt-6.1-sol`, `gpt-6.2-sol` or another use of `gpt-6-astra` only when the owner asks.
- The commands for a plan check, a review and an implementation call, how to integrate and clean up a run, and why resume stays disabled: `docs/development-guide/codex-protocol.md` "Calling Codex from Claude Code".
- `/codex:review` and `/codex:adversarial-review` are owner-invoked only, and the plugin's stop-time review gate stays off.

## Hooks

The hooks in `.claude/settings.json` are bounded and local, run under `python -I`, and none calls a model. SessionStart injects a short local summary; PreToolUse (`install_guard.py`) lets an exact, owner-approved `bootstrap.py install` or `install-skill` command run without a prompt and asks the owner otherwise; `report_event.py` appends one event line per call for the workbench and delivers pending owner notes; the status line prints one line. The Stop gate stays unregistered under `AGENTS.md` "Sprint rules". What each hook may and must never do, and the runtime checks before relying on hooks on a machine: `docs/development-guide/claude-session-operations.md` "Hooks".

## Tools and skills

- Install an allowlisted tool with `python tools/toolchain/bootstrap.py install <id>`, then run its probe. The owner approves each reviewed installer and lockfile revision once, by running `python tools/toolchain/bootstrap.py approve` in a terminal; never run or simulate that step yourself.
- Install a pinned third-party skill with `python tools/toolchain/bootstrap.py install-skill <id>`. Edit project skills only in `.agents/skills/`, regenerate `.claude/skills/` with `python tools/skills/sync.py`, and check them with `python tools/skills/sync.py --check`.

## Knowledge wiki

- Follow `docs/wiki/SCHEMA.md` for ingest, query and lint. Ingest only when the owner asks. File a query answer back only when it has lasting value and evidence.
