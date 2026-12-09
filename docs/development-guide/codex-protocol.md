# Codex protocol

The rules for Codex calls and the review and implementation protocol that `AGENTS.md` "Team protocol" points to. This guide has the authority of `AGENTS.md` and `CLAUDE.md`, which name it, and changing it follows the rules for changing them.

Until 1.0 ships, `AGENTS.md` "Sprint rules" (owner, 30 November 2026) allow three kinds of Codex call: a gate ruling, one review of a large item, and a call the owner asks for. "Calling Codex from Claude Code" and "Quick reference" below say how those run. The sections in between hold the full protocol, which returns when the sprint rules end; where they differ from "Sprint rules", "Sprint rules" win.

## Team protocol detail

Roles (Codex):
- Codex is the independent reviewer and, under "Pair implementation", a co-implementer, both only within "Sprint rules" above. The default model is GPT-6.1 Sol (`gpt-6.1-sol`) for routine plan checks and reviews, scoped verification rounds and mechanical checks. Codex Astra (`gpt-6-astra`) is the senior reviewer: it gives the final ruling at three gates (the stage 2.4 day-7 go/no-go, the migration format freeze and the 1.0 architecture freeze), and it runs the plan check and the full review for critical-path changes, behaviour or contract changes and substantive design or ADR decisions, escalation diagnoses, joint attacks and milestone audits. Codex works read-only unless a packet assigns it a separate worktree, allowed files, an acceptance check and a stop condition, and it never commits to the main worktree.

Model calls:
- Pass the model and the effort explicitly on every call. Do not rely on inherited defaults.
- Codex calls default to `max`. Use `ultra` for joint attacks, escalation after repeated failure, coupled decision packages and the three Astra gates. If `ultra` is unavailable, say so and fall back to `max`. Use `high` only for mechanical checks that no script can do.
- Speed tier (owner decision, 4 October 2026): use `fast` for every plan check, review and scoped verification round, critical paths included, and for mechanical checks. Use the standard tier only for gate rulings, joint attacks and escalations.
- Sol works in a proactive persistent mode. Every review packet states "review only; do not perform follow-up work", and review calls stay read-only.

Packets and replies (review replies; the packet and privacy rules are in `AGENTS.md`):
- Review results follow `schemas/review-result.schema.json`: finding ID, severity, evidence (`path:line` with file digest), counterexample, suggested experiment, verification status.
- The integrator answers each finding with `adopt`, `reject_with_evidence` or `needs_verification`.
- After two proposer/reviewer rounds without new evidence, stop exchanging positions and design an adjudicating experiment.

When review is required (suspended under "Sprint rules", which keep one Codex review of large content; it returns when the owner ends them):
- A non-trivial task gets a plan check before implementation and a review of the current candidate before commit. Both are mandatory for critical paths, behaviour or contract changes, and substantive design or ADR decisions. Pure spelling, formatting and mechanically provable generated-file syncs are exempt; record the reason.
- An unchanged approved plan may reuse its plan check. The final review must cover the current candidate, not an earlier diff.
- Critical paths are listed in `docs/development-guide/AGENT_BRIEFING.md`.
- Owner-dictated rule text: `AGENTS.md` "Rule text".

Review rounds (keep reviews few and decisive; under "Sprint rules" a review of large content is one round with no verification round until the owner says otherwise, and these rules apply in full only to gate rulings and calls the owner asks for):
- Review a finished candidate once: after the implementation is complete and its checks pass, not after each step. Batch related changes into one candidate.
- Only `blocker` and `major` findings block a commit. `minor` and `nit` findings never start another round: fix them in the same pass when the fix is trivial and local, otherwise record them as deferred.
- After fixing blocking findings, run a scoped verification review of the current candidate: it checks only whether each blocking finding is fixed and whether the fix introduces a new `blocker` or `major`. Do not request another full review.
- Each candidate gets at most one full review and two scoped verification rounds. If a blocking finding remains after that, stop iterating and give the owner a short decision: the remaining findings, the evidence and the options (an adjudicating experiment, escalation, or commit under an owner exception).
- A plan check runs once per task. A changed plan gets a scoped re-check of the changes only.
- Every packet states the acceptance check and what is out of scope, and the reviewer stays within it.
- Spend spare subscription quota on parallelism, not on more serial rounds: every full review of a critical-path change runs as at least two independent shards run concurrently (split by files or by concern), and the blocking findings of every shard are resolved before commit. Other full reviews may run as one shard. Paid API calls still reserve budget first.

Risk tiers (owner decision, 2 October 2026; their Codex calls are suspended under "Sprint rules"):
- Critical paths (briefing section 3) keep every rule above.
- Other code and tools: no plan check unless the change alters behaviour or a contract; one Sol review with `--speed fast` of the finished candidate; no verification round for findings below `major`.
- Documentation, wiki and progress pages that record owner decisions or measured results: no Codex review; run the wiki and agent-rules checks.
- Process budget: `AGENTS.md`.

Pair implementation (Claude and Codex write code together; off under "Sprint rules" unless the owner asks):
- Enabled: Codex writes code only through the wrapper's `--kind implement`, which creates the packet's worktree and branch itself, runs Codex there in the workspace-write sandbox, rejects any change outside the allowed files and any commit, ref, Git config, hook or link change, and runs the acceptance check in the same sandbox. The wrapper never merges.
- The Windows sandbox available without administrator rights enforces the filesystem boundary (so a push to a local repository fails) but not a network firewall. Git transports are off in the default configuration Codex and the acceptance check receive, but a process can override that, so pushes over the network and other network use are only instructed away. Firewall isolation needs the elevated backend, which is an owner decision.
- While an implementation call runs, nobody commits, tags or pushes in the repository: any ref change invalidates the run.
- The integrator splits a task with separable parts into disjoint packets. Each packet names its own worktree, allowed files, acceptance check and stop condition. Codex implements its packets in parallel while Claude implements the rest; the integrator merges and commits.
- Codex first: while Codex subscription quota allows, every separable part of a task goes to Codex. Claude keeps planning, interfaces and acceptance checks, the parts that cannot be separated, integration and review of Codex's changes. Read-only Codex screening of existing code (sharded, concurrent) is encouraged ahead of a fix phase; its findings are leads until an experiment confirms them.
- No one reviews their own code. Claude reviews Codex-authored changes, and a separate Codex call reviews Claude-authored ones. A Codex-authored critical-path change also gets a review from the other Codex model.
- Codex never commits to the main worktree or pushes. The integrator reviews `changes.patch`, applies it to the main worktree and removes the finished worktree with `--cleanup`. The review rules above apply to the merged candidate.

Records (the budgets are in `AGENTS.md` "Records and budgets"):
- Every model call gets a unique call ID and one private ledger record under `work/loop-memory/ledgers/`, written by the calling wrapper: packet digest, resolved model and effort, channel, source identity, outcome and cost status. Keep subscription usage apart from paid API charges, and reserved, estimated and billed amounts apart. Record an unknown cost as `null`, never as zero.
- The public wiki records closed problems, accepted decisions and sanitized evidence, not individual calls.

## Calling Codex from Claude Code

- Call Codex only as `AGENTS.md` "Sprint rules" allow: a gate ruling, one review of large content, or a call the owner asks for.
- Use the wrapper for every automated call. It passes the model (`gpt-6.2-astra` for a review of a large item; `gpt-6-astra` or `gpt-6.2-astra` with every `--gate`; `gpt-6.1-sol`, `gpt-6.2-sol` or another use of `gpt-6-astra` only when the owner asks, each with the owner's default effort), the effort and the speed tier explicitly, uses a fixed read-only policy for plan checks and reviews, ignores the user Codex config (its sandbox mode, MCP servers and plugins; sign-in must use the default file-backed store), accepts no arbitrary CLI passthrough, and rejects a run whose reported model, effort or sandbox differs from the request or whose speed tier was dropped.
- Review of a large item: `python tools/agents/codex_review.py --kind review --packet <file> --model gpt-6.2-astra --speed fast`
- Plan check, only when the owner asks: `python tools/agents/codex_review.py --kind plan --packet <file>`
- Implementation, only when the owner asks: `python tools/agents/codex_review.py --kind implement --packet <file>`. The packet carries one `implement-contract` block (allowed files, acceptance check, stop condition; see `templates/problem-packet.md`). The wrapper creates `work/worktrees/<call-id>/` on branch `codex/<call-id>` from the committed HEAD, so commit what Codex needs to see before the call. It verifies the reported model, effort, sandbox and writable roots, rejects changes outside the allowed files and Git-state or link changes, and runs the acceptance check inside the Codex sandbox. Exit 0 means valid with a passing acceptance check, 4 a valid run whose check failed.
- Integrate a valid run by reading `work/reviews/<call-id>/changes.patch` and `report.md`, reviewing the change, applying it with `git apply`, and running the checks for the changed area. `meta.json` lists critical paths the change touches; those also get the read that `AGENTS.md` "Sprint rules" require. Then run `python tools/agents/codex_review.py --cleanup <call-id>`, also after a rejected or invalid run.
- Resume stays disabled in the wrapper until isolated tests show that it keeps the model, effort, sandbox and schema. Start a fresh read-only call instead. (Observed on 2026-09-29: a `resume` without `-m` ran on a different model.)
- `/codex:review` and `/codex:adversarial-review` are owner-invoked only. The Codex plugin is optional. Direct CLI automation through the wrapper is the supported path, and the plugin's stop-time review gate stays off.

## Quick reference

- Sprint rules (owner, 30 November 2026; `AGENTS.md`): a gate ruling, one review of a large item (one round, no verification round, until the owner says otherwise), and any other call only when the owner asks. A critical-path code change gets its read from a fresh smaller Claude subagent or Gemini, not from Codex.
- Packet: `templates/problem-packet.md` (seven parts). Replies: `adopt`, `reject_with_evidence`, `needs_verification`, stored as `{"<finding id>": "<reply>"}` in `work/reviews/<call-id>/dispositions.json`. Only `blocker` and `major` block; `minor` and `nit` are deferred; a blocker left after the round goes to the owner as a decision.
- Review of a large item: `python tools/agents/codex_review.py --kind review --packet <file> --model gpt-6.2-astra --speed fast`
- Gate rulings: `--model gpt-6-astra` or `--model gpt-6.2-astra` (owner, 30 November 2026), each with `--effort ultra --gate day7-go-no-go|migration-format-freeze|architecture-freeze`, on the standard tier.
- Implementation, only when the owner asks: `python tools/agents/codex_review.py --kind implement --packet <file>` (packet with an `implement-contract` block), then review and apply `changes.patch`, then `--cleanup <call-id>`. No commits, tags or pushes in the repository while a call runs. On Windows the sandbox enforces the filesystem boundary but not a network firewall.
- Plan checks, Sol reviews, verification rounds, risk tiers, review shards and "Codex first" are in the sections above and return when the sprint rules end, or earlier when the owner asks.
