---
id: development-loop
type: workflow
status: verified
visibility: public
summary: How a task moves through orientation, plan, implementation, one read before merge, recording and merge under the 1.0 sprint rules.
related: [owner-decisions-2026-09-29, owner-decisions-2026-09-30, owner-decisions-2026-11-26-context-and-test-tiers, owner-decisions-2026-11-30-sprint, owner-decisions-2026-12-09-k2-render-core]
supersedes: []
claims:
  - {id: working-loop, evidence_kind: source, path: CLAUDE.md, checked_at: 2026-12-09}
  - {id: sprint-rules, evidence_kind: source, path: AGENTS.md, checked_at: 2026-12-09}
  - {id: wrapper, evidence_kind: source, path: tools/agents/codex_review.py, checked_at: 2026-12-09}
  - {id: critical-paths, evidence_kind: source, path: tools/agents/critical_paths.json, checked_at: 2026-12-09}
  - {id: stop-gate-unregistered, evidence_kind: source, path: .claude/settings.json, checked_at: 2026-12-09}
---

# Development loop

The loop that `CLAUDE.md` "Working loop" sets, under the sprint rules in `AGENTS.md` ([owner, 30 November 2026](../decisions/owner-decisions-2026-11-30-sprint.md)), which hold until 1.0 is released. The loop before the sprint, with a Codex plan check and a Codex review of every candidate, is in this page's history.

1. **Orient.** Read the session summary, [the index](../index.md) and the recent [log](../log.md), then look up only what the task needs (`AGENTS.md` "Context and retrieval"). Restate the goal and the acceptance check.
2. **Plan.** For a non-trivial task, write the plan and its acceptance check. There is no Codex plan check during the sprint.
3. **Implement** in small steps and run the per-commit checks that `AGENTS.md` "Verification" lists for the changed area ([test tiers](../decisions/owner-decisions-2026-11-26-context-and-test-tiers.md)). Claude Opus and Claude subagents implement. A subagent's writing task runs in its own worktree and never touches main, commits or edits the wiki. Codex implements only when the owner asks, through `python tools/agents/codex_review.py --kind implement` in its own sandboxed worktree; while a call runs, nothing may change the repository's Git state, `.git/info` included.
4. **Read.** A code change on a critical path (`tools/agents/critical_paths.json`) gets one read before its pull request merges, by a fresh Claude subagent on a smaller model or by Gemini, which is given the diff and the acceptance check, not the author's conclusion. Large content (a line's finished candidate, a freeze, a core interface) also gets one Codex review on `gpt-6.2-astra`, at most one round per item, through the wrapper; each finding is answered in `work/reviews/<call-id>/dispositions.json`.
5. **Record.** The wiki changes at milestone exits and frozen-contract changes, not after every task. A Codex call's finding dispositions are recorded after the call.
6. **Merge.** The integrator merges its own pull request when `AGENTS.md` "Merging" allows it: the per-commit checks and CI's fast tier pass on the final head and the pull request body lists them, the read is done, and nothing in it is under "Ask the owner". The record of an owner decision (its page, the index and log, and the plan lines that point to it) goes straight onto main once the wiki checks pass ([owner, 9 December 2026](../decisions/owner-decisions-2026-12-09-k2-render-core.md)).
7. **Clean up.** When a worktree's work is finished, its build caches are deleted before the session ends (`cargo clean` for `rust/` and `renderer/bridge/`; owner, 20 November 2026).

The Stop gate (`.claude/hooks/stop_gate.py`) stays unregistered during the sprint: the `Stop` entry in `.claude/settings.json` runs only the reporting hook. Its tests still run with the agent-rules checks.

Escalation: three effective iterations on the same problem bring in a fresh Claude subagent or Gemini for an independent diagnosis; the same fix idea twice, or a regression, escalates early; two more failed iterations after its instructions bring in the Fable solver; the hardest problems get a joint attack decided by experiment.
