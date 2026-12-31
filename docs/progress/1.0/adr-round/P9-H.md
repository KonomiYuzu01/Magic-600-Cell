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
part you do not touch `panel/rows.rs`, the command table or the host.** Build the record, `make`, `edit`, `page` and `list` as functions over the panel's record store; joining them to rows and to the host is the second part, below.

**The record** `claim/<id>`, id = `c` and a number counted per profile, never used again:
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
its origin by an edit: `origin` is written once and no edit reaches it. A deleted claim that something links to and that leaves a dead link without a word: it stays listed as put away (`{"away":true}` is an edit, and so is bringing it back). A text cut without saying so. A path of the solver's
disk in a record: file names only.

**Tests first.**
1. Make, edit, reopen: the same bytes; two edits at one revision: the second is refused and names the present one.
2. The verdict for each state of a run in the model, for a missing run, for a changed sentence, for a changed assumption and for a sentence changed and changed back.
3. An edit that carries `origin`, `verdict` or an unknown member is refused.
4. Every limit at its value and one above; control characters; a sentence of blanks.
5. A torn or damaged record: that claim says so, the others still list.
6. The words "Pass" and its kin occur in no string of `claims.rs` other than by the model's own function.

**Checks on Linux** (no window needed): `cd rust && cargo test --locked --offline -p c600-research -p c600-evidence -p c600-archive`, `cargo fmt`, `cargo clippy -D warnings` for what you touched.

**Second part, when R0's rows are pushed** (merge `origin/claude/k2-adr-r0` into your branch).
- The rows stand in `panel/rows.rs` (`ROWS`, 13 then): `research.claim.make {claim: ClaimText, origin: ClaimOrigin?}` and `research.claim.edit {claim: ClaimRef, edit: ClaimText}`; no token, no gate, undo `none`. `ClaimRef` is `{"record":"claim/c3","version":n}`, and `version` is the claim's `revision`. The researcher's own scripts, the
  palette and keys may call both, as the other research rows (ADR-D02.1); a session of the solving profile never.
- Serve both in `panel/host.rs`: one record in one write; a refusal writes nothing.
- Reading without a new row or C function: `research.claims` without `group` gains the member `own`, which is `list`; with `group` = `claim/c3` it answers `page`. The answers on shipped claims stay byte for byte.
- **A record with a member that this build does not know is damaged**, as `claims.rs` has it: the claim stays in the list with the reason, its page has no record, no edit is taken, and its bytes stay in the store as they are. The reason names the member, so that the solver sees that a newer program may have written it. Nothing of such a record is shown as a sound claim. The answers `page` and `list` may gain members later; the window passes over those.
- A page gains `pictures`, beside `tried` and in the order of the record's pictures: `there` or `missing`. A running check is no verdict and not in the page: the window has it from the jobs, and the verdict stays what it was until the run has ended.
- Pictures: the window grants the file with `m6h_research_grant_read` under the name `picture/<digest>`; the row checks PNG, digest and at most 16 MiB, copies it to `pictures/<digest>.png` in the research session's folder, and only then writes the record. A picture that is gone or changed reads "missing".
- Files: `panel/{host,rows}.rs`, `renderer/bridge/host/src/research.rs`, `rust/c600-research/tests/{panel,claims}.rs`, the host's research tests. Tests: all four functions through the rows and after a reopen; a stop before and after the picture and before and after the record; a wrong digest, a file above the limit, no PNG; a call from an own
  script of the researcher, which the layer refuses today for a served row and R0's second part lets through, and the same call in a solving session refused; no answer of a claim holds a word, a preview or a macro.

**Report.** Branch and last commit; the public functions of `claims.rs` with their types; which words you took for the verdict and from where; what the second part needs from R0 and from the host; anything in this brief that turned out wrong.
