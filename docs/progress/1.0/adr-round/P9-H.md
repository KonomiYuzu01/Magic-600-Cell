# P9-H. Claims: a page for one sentence, what it rests on and how it was checked

You work alone in the public repository Magic 600 Cell. Start from `origin/claude/k2-b`, make the branch `claude/k2-adr-p9h`, commit in small steps and push it. No pull request, never main.
Read `AGENTS.md` first (rules). Every path below is relative to the repository. Do not search `research/`, `docs/wiki/` or `work/`.

**Goal.** Research becomes a room of the window. Its unit is the claim: one sentence with a page of its own. A number that stands somewhere in the window, for example N or the length of a cycle, can be made into a claim by a right click, and
the claim takes along where the number came from. You build the record, its rules and its page as data; the window's part is made elsewhere.

**Clause (ADR-D02.44, revision 7).** "Research is a room. A claim has one page: the sentence, what it assumes, what was tried, pictures, the exact check, the verdict. A number in the window can be made into a claim, which takes the state, the
number of turns and the picture along."

**What is there.** `rust/c600-research/src/panel/`: the rows of the research panel (`rows.rs:49`, eleven rows, and `table()`, which insists that the command table holds each), the service (`host.rs`: `serve`, `read`, `restore`) and the records
`research.run/<sha>` and `research.reproduction/<same>`; tests in `rust/c600-research/tests/panel.rs`. The words and the model of evidence: `rust/c600-evidence/src/model.rs`. The shipped claims, read only, are bound in
`rust/c600-archive/src/bindings.rs:65`. The host keeps research in a session of its own beside the solve: `renderer/bridge/host/src/research.rs` (`m6h_research_invoke` `:1497`, `m6h_research_read` `:1565`), under the rule that nothing of it
crosses into the solve.

**Files you own.** New `rust/c600-research/src/claims.rs` with one `pub mod` line in `lib.rs`, new `rust/c600-research/tests/claims.rs`. **The two rows `research.claim.make` and `research.claim.edit` come with another package (R0), so in this
part you do not touch `panel/rows.rs`, the command table or the host.** Build the record, `make`, `edit`, `page` and `list` as functions over the panel's record store; joining them to rows and to the host is the second part, when asked.

**The record** `research.claim/<id>`, id = `c` and a number counted per profile, never used again:
```json
{"format":"research-claim-1","sentence":"N falls by one at every repair of this kind","assumes":["…"],"tried":[{"text":"…","run":"research.run/…"}],
 "pictures":[{"digest":"…","caption":"…"}],"check":{"kind":"none"},"links":["research.obligation/…","c3"],
 "origin":{"from":"solve","value":"N = 14","state":"<digest>","turns":1204,"step":1204,"jumble":true,"picture":"<digest>","taken":1767170000},"revision":4}
```
`origin` is null for a claim written by hand, `{"from":"file","name":"…","digest":"…"}` for one that starts from a file. Limits: sentence 1 to 500 characters, 32 lines of 500 in `assumes` and `tried`, 16 pictures, 64 links, 256 KiB in all.
`check` is `{"kind":"none"}` or `{"kind":"run","run":"research.run/…","claims":"<digest of sentence and assumes>"}`.

**The page** (`page(id)`) gives the record and a verdict that is **derived, never stored and never typed**: take the words that ADR-D02.46 and `rust/c600-evidence/src/model.rs` already have, no new ones. No check: the word for "not checked".
A check whose `claims` digest is not that of the present sentence and assumptions: not checked, with the line "The sentence was changed after the check." A run that failed, was stopped or is missing never reads as passed.

**Must never happen.** "Pass", or its word in the model, without a run that is there, finished and made for this very sentence. A way from a claim back into a solve: no word, preview, target or macro can be taken from it. A claim that loses
its origin by an edit: `origin` is written once and no edit reaches it. A deleted claim that something links to and that leaves a dead link without a word: it stays listed as put away. A text cut without saying so. A path of the solver's
disk in a record: file names only.

**Tests first.**
1. Make, edit, reopen: the same bytes; two edits at one revision: the second is refused and names the present one.
2. The verdict for each state of a run in the model, for a missing run, for a changed sentence, for a changed assumption and for a sentence changed and changed back.
3. An edit that carries `origin`, `verdict` or an unknown member is refused.
4. Every limit at its value and one above; control characters; a sentence of blanks.
5. A torn or damaged record: that claim says so, the others still list.
6. The words "Pass" and its kin occur in no string of `claims.rs` other than by the model's own function.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-research -p c600-evidence -p c600-archive`, `cargo fmt`, `cargo clippy -D warnings` for what you touched.

**Report.** Branch and last commit; the public functions of `claims.rs` with their types; which words you took for the verdict and from where; what the second part needs from R0 and from the host; anything in this brief that turned out wrong.
