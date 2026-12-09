---
name: codex-dialogue
description: Run a Codex review of large content (a line's finished candidate, a freeze, a core interface) or a gate ruling for Magic 600 Cell through the project wrapper. Use only for a Codex call that AGENTS.md "Sprint rules" allow or the owner asks for.
---

# Codex dialogue

Use only `tools/agents/codex_review.py`; it passes the model, the effort and the speed tier explicitly and rejects a run that differs. Never call `codex exec` directly for project work.

1. Write a seven-part packet from `templates/problem-packet.md` into `work/reviews/packets/<slug>.md`. Remove credentials, private paths and personal data. Keep raw error text, the relevant code and the failed results.
2. Choose the call:
   - Review of large content: `python tools/agents/codex_review.py --kind review --packet <file> --model gpt-6.2-astra --speed fast`
   - Gate ruling: `--model gpt-6-astra` or `--model gpt-6.2-astra`, with `--effort ultra --gate <gate>`, on the standard tier.
   - Implementation, only when the owner asks (a separable packet with an `implement-contract` block): `python tools/agents/codex_review.py --kind implement --packet <file>`. Review `changes.patch` yourself, apply it with `git apply`, run the checks, get the read that "Sprint rules" require for critical paths, then `--cleanup <call-id>`.
   - A plan check, another model or another tier only when the owner asks; then follow `docs/development-guide/codex-protocol.md`.
3. Read `work/reviews/<call-id>/review.json`.
4. Answer every finding with `adopt`, `reject_with_evidence` or `needs_verification` in `work/reviews/<call-id>/dispositions.json`. Fix what blocks; defer `minor` and `nit` findings.
5. One round per item, with no verification round, until the owner says otherwise. Report any blocking finding that remains to the owner.
