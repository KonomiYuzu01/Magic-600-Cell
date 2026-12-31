# Overlay records on frozen language text

Status: register started on 23 November 2026 by the LP4 line. An overlay record says how a frozen clause is read or
completed after an owner decision, where editing the clause would change bytes that must stay as they are, such as a
file of the frozen format candidate (`docs/architecture/1.0/language/format-packet/candidate.json`). An overlay record:
- edits no frozen text;
- accepts no ADR;
- changes no format.

The command layer's readings of 23 November 2026 are recorded with their rows in [the command table](command-table.md).

## OV-1. What a run record holds for replay (chapter 05; EV2.9)

- **Authority.**
  - Owner, [23 November 2026](../../wiki/decisions/owner-decisions-2026-11-23-lp4-lp5-start.md), item 2.3: replay
    inspects recorded effects and never re-executes them, as a PHS.52 revision of chapters 05 and 09.
  - The integrator's ruling of the same day: chapter 05 is a file of the frozen format candidate, so its bytes stay
    as they are, and its part goes here. Chapter 09's part is DET.7, amended in place.
- **Clauses.**
  - Chapter 05's row for the run record: `c600-run-draft`, reserved under FP.4, in the table of record kinds.
  - Chapter 04's EV2.9.
  - Chapter 09's DET.7 as amended.
- **Reading.** Beside its reproducibility key (`ReproKey`, DET.1), a run record that is to be replayed holds the run's
  host trace in order:
  - each read, with the input it was answered with;
  - each tariff charged, since EV2.4 compares the charges;
  - each preview or sink effect, with its row, its request and the bytes it produced;
  - the outcome.

  Replay answers reads from those captured inputs and compares each effect at the same trace position. Nothing outside
  the record is captured or consulted: there is no isolated replay sink, ambient file or clock.
- **What it changes.** Nothing in the frozen format. `c600-run-draft` stays reserved, and its form is written within
  FP.4's reservation when the record producer is built. A producer whose effectful runs should be replayable captures
  the trace above.
- **A record without the trace** stays inspectable as recorded evidence. Replay refuses an effect the record does not
  hold with `EV2:capability.debug_write_forbidden` and writes nothing.
- **Tests.** CT-EV2-10 (`rust/c600-debug/tests/replay.rs`).

## OV-2. The 1.0 log file's record (chapter 05's catalogue; ADR-D01.80 to .84)

- **Authority.**
  - ADR-D01.80, .81 and .84 (`docs/architecture/1.0/design/adr/ADR-D01-rev5-documents.md`, frozen at A7): LP4
    builds the 1.0 log format and its compiler, and names the extension.
  - The rule of [22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-adr-d01-overrules.md): where
    ADR-D01 conflicts with a frozen clause, ADR-D01 wins.
  - The integrator's adoption of this record on 23 November 2026.
- **Clauses.** Chapter 05's PS1.12 and its catalogue of formats, and FP.4's list of format identifiers.
- **Reading.**
  - PS1.12 says that nothing in the catalogue freezes a format. The log's record is `c600-log-draft`, version 1.
  - Like the descriptors PS1.12 names, it keeps `-draft` until its own packet.
  - The file is plain canonical JSON, or stored gzip above 250,000 bytes, with the extension `.c600log`.
  - ADR-D01.80 as revision 7 has it adds goals, branches with their names and states, marked stretches, layers of
    locks, the plan of the orbits and notebooks. They stand in extensions of version 1 of `c600-log-draft`, each only
    where the solve has any. A closed layer is a required extension, with the sets and blocks that it holds, so an earlier
    build refuses such a log and never opens it unlocked. The others are not required, open layers included. Orbits that
    are locked by themselves stand in the log as before.
- **What it changes.**
  - The log is a product exchange file written from the session store. It adds no session-store record kind.
  - It changes no byte of the frozen migration format or of chapter 05.
  - Its FP.4 row and its catalogue row follow at the format's next versioned change.
  - The extension, the gzip threshold and the MPUlt cap (0.4's: 10,000 native moves, 20,000 sequence entries,
    16 MiB) are the integrator's defaults.
  - `c600-log` has path dependencies only. A real compressor would be a product dependency and goes to the owner.
- **Tests.** `rust/c600-log/tests/` (compile gates, dependencies, interchange).

## OV-3. The learning path's step order (chapter 04, EV5.6 and EV5.18)

- **Authority.** The integrator's ruling of 23 November 2026: record the change here, and do not edit EV5.6. The
  owner chose the manual as the source of first use on 23 November 2026
  ([decision](../../wiki/decisions/owner-decisions-2026-11-23-lp4-lp5-start.md), item 2.5). The mathematician's
  pass checks this record together with the learning path. Where the mathematician disagrees with a move, the concept
  keeps its frozen step and the conflict goes to the integrator.
- **Clauses.**
  - Chapter 04's EV5.6, the seven steps and their concepts.
  - EV5.8's soft disclosure: a goal flow's keys open with their concept terms already introduced.
  - EV5.10's term check: a definition uses terms at its own level or lower.
  - EV5.18's qualified names.
- **Reading.** A concept cannot be taught after a concept whose definition uses it, or after a goal flow's key that
  needs it (EV5.8). Where a definition taught at an earlier step, or a key an earlier step opens, uses a concept that
  EV5.6 places at a later step, the concept is taught at the earlier step and revisited at its frozen step. The path
  is `docs/progress/1.0/glossary/learning-path.json`, with its rows in `terms.json`; the keys are `KEYS` in
  `rust/c600-command/src/disclosure.rs`.

  | Concept (row) | EV5.6 step | Step in the path | Used by (a definition or a key at the earlier step) |
  | --- | --- | --- | --- |
  | Theorem (`theorem`) | 5 | 1, revisited at 5 | Basis, Reachability claim |
  | Certificate (`certificate`) | 7 | 1, revisited at 7 | Basis |
  | Digest (`digest`) | 7 | 1, revisited at 7 | Job result |
  | Identity level (`identity-level`) | 6 | 1, revisited at 6 | Specification, Digest |
  | Declared domain (`declared-domain`) | 5 | 1, revisited at 5 | Specification |
  | Literal word (`literal-word`) | 4 | 1, revisited at 4 | The `operation.check` key: chronological prefix coverage of the literal word |
  | Complete effect (`complete-effect`) | 4 | 1, revisited at 4 | The `operation.check` key, which checks the full effect |
  | Invariant (`invariant`) | 5 | 1, revisited at 5 | The `view.residuals` key, which shows invariant diagnostics |
  | Word (`word`) | 4 | Taken from the manual; step 4 revisits its named alphabet and identity | The manual's chapter 1 teaches it first, with jumbling words only |
  | Flow rule (`flow-rule`) | 6 | Waits at 6 | Not learner-facing until LQ2 decides (EV5.9) |

  Thirteen concepts that EV5.6 does not list are taught where a definition or a key first needs them:

  | Concept (row) | Step | Used by |
  | --- | --- | --- |
  | View (`view`) | 1 | Base revision |
  | Statement (`statement`) | 1 | Claim, Standing, Statement form, Negation pair, Evidence graph, Theorem |
  | Evidence (`evidence`) | 1 | Claim, Evidence words, Verdict |
  | Admitted domain (`admitted-domain`) | 1 | Covered set |
  | Sticker (`sticker`) | 1 | Identity level |
  | Source range (`source-range`) | 2 | Diagnostic |
  | Keyboard key (`keyboard-key`) | 3 | Binding |
  | Menu letter (`menu-letter`) | 4 | Cost alphabet |
  | Revision reference (`revision-reference`) | 4 | Recording |
  | State derivation (`state-derivation`) | 6 | Derived state |
  | Gauge (`gauge`) | 7 | Exact transport |
  | Canonical ID (`canonical-id`) | 1 | The `object.inspect` key |
  | Model identity (`model-identity`) | 1 | Canonical ID's "its model"; the `file.keymap.check` key at step 3 |

  EV5.6's "evidence words" at step 1 are the Evidence words row and its seven word rows: Proved, Conditional, Finite
  instance, Refuted, Open, Incomplete and Typed inconsistency, with Not found within budget. Step 1's fixture answers
  with one of them. Step 6's "why a preview is refused" is the Capability separation row with the Declassifier row: a
  program either reads state or prepares previews (RTE.24). The path also takes Residual and Work sheet from the
  solving glossary. The `view.residuals` key shows residuals. The work sheet keys need Work sheet, and so does step 4's
  "fresh preview on reuse" (LB7.2), which is the Work sheet row's rule.

  Specification and Not meant stay at step 1, as EV5.6 places them. Each records a forward use of Principle record,
  which step 5 teaches, as EV5.6's own note allows. Assistance provenance keeps its frozen step 4. Workspace record,
  taught at step 3, records a forward use of it, because its "where required" applies only to stored words (PS1.32,
  LB7.3), which step 4 teaches. The step numbers do not change. The dependency order is:
  - steps 2, 3 and 4 after step 1;
  - step 5 after step 4;
  - step 6 after steps 2, 3 and 5;
  - step 7 after step 6.

  Two level moves follow EV5.10's level rule:
  - Alignment domain (`alignment-domain`) moves from L6 to L1. N and In_c, A_c, L1 rows that the L1 rim summary shows,
    use it, and the manual teaches domains in chapter 1. The L1 definition keeps the coset γK⁺ in words and drops the
    link to Coset (L6), and the two rows drop their forward records.
  - Declared domain (`declared-domain`) moves from L6 to L2. Specification (L2) uses it, and it is the genus of
    Admitted domain (L2): an admitted domain is a declared domain with a membership test (EV5.18). Specification drops
    its forward record.
- **Other readings in the glossary.** These are recorded in `terms.json` and rendered into `glossary.md`.
  - "Twist" is a homonym with no bare sense: `twist-full` and `twist-jumbling`.
  - Bare words read as follows. Key is the keyboard key and block the achievement block (EV5.18). Macro is a macro.
    Witness is the witness word. Chamber is the cut chamber, LP4's reading, since EV5.18 sets only cut chamber against
    flag chamber. Every other homonym is refused when bare.
  - "Protection level" reads as identity level, and the flow label's "provenance" as assistance provenance.
  - Census rank: EV5.18's row says what the rank counts is not established. The mathematician cites Theory Lemma 6,
    r(A) = |M(A)| - 1, which holds on all 35 orbits of `census.json`. The row now states it and is learner-facing.
  - Cap cover uses manual 2.2's definition. That adds an eighth recorded first-use exception, because chapter 2's
    introduction mentions cover before section 2.1 names cut cells.
  - Section 6's ambiguous citations are qualified in each row's `source` field, under partition default 19:
    - "Q7 (a)" becomes "DT-M1 Q7 (a)";
    - "default 10", "default 9" and "default 7" become "partition default" 10, 9 and 7;
    - "access policy: LQ14" becomes "LQ14 (access policy)".
- **What it changes.** No frozen text. The term check (`build.py --check`) and `tests/test_glossary.py` enforce the
  order.
- **Tests.** CT-EV5-02 in part: `tests/test_glossary.py` runs the review clause (every row and step records the
  mathematician's review of 24 November 2026) and the path's clauses, and `rust/c600-command/tests/disclosure.rs`
  checks the flow goals against the disclosure data. Flow rule waits at step 6 for LQ2 (EV5.9). BS3's branch of
  EV5.9 (CT-EV5-04) waits for LQ2.
- **The mathematician's pass, 23 November 2026.** The mathematician agrees with every move above and with the eleven
  additions. They disagreed with moving assistance provenance to step 3, so it keeps its frozen step, as stated above.
  They asked that step 4 revisit Word, also stated above. Their findings on the learning path, the principle records
  and the glossary rows are fixed in the same pull request.
- **The mathematician's review, 24 November 2026 (EV5.14).** The mathematician reviewed every row of `terms.json`,
  the seven steps and the 27 keys, in two shards. Their findings are fixed in the rows, the path, the keys and
  `build.py`. The path check no longer lets a row's recorded level forward excuse a use the path has not taught; with
  the old data it now refuses Specification's use of Declared domain and View's use of Profile at step 1. The moves
  they asked for are recorded above: the evidence words, Declared domain, Canonical ID and Model identity at step 1;
  Literal word, Complete effect and Invariant at step 1 for the step's keys; Capability separation at step 6; Residual
  and Work sheet assumed; and the two level moves. Each row's and step's `review` says what they found.

## OV-4. Where recordings and playback states are kept (chapter 05, PS1.44; FP.37)

- **Authority.** The integrator's ruling of 23 November 2026 for LP4-9: if the payloads' carrier departs from chapter
  05's catalogue, the departure is recorded here and no frozen text is edited. PS1.12 says that nothing in the
  catalogue freezes a format.
- **Clauses.**
  - Chapter 05's PS1.16 (the workspace record's carrier), PS1.30 (the recording) and PS1.44 (the playback state).
  - The catalogue's rows for a recording (`c600-recording-draft`, reserved under FP.4) and a playback state
    (`c600-playback-draft`, FP.37).
  - The format packet's FP.12 (a workspace record's fields) and FP.37 (the playback state's wire form).
- **Reading.**
  - Recordings and playback states are records of the command layer's journal. That journal has the draft format
    `c600-command-journal-draft-1` (`rust/c600-session/src/command_store.rs`).
  - Its record kind `command_workspace` holds `id`, `kind` and `value`. Such a record takes no action number, no
    transaction cites it, and it creates no undo target, as PS1.44 requires.
  - A recording's value is a record object under FP.9, of kind `c600-recording-draft`. A playback state's value is
    inline, of kind `c600-playback-draft`.
  - The value bytes are draft JSON, not FP.37's wire form. FP.12's `dependencies`, `action` and `revision` fields are
    not written yet.
- **What it changes.**
  - Nothing in the frozen migration format: the command journal is a draft.
  - FP.37's wire form and its `playback_storage` vectors are written when the command journal moves to the migration
    format. Until then, a reader built before LP4-9 stops at the new record kind.
- **Open.** Reset and import are not built on the command layer's path: they answer `KN5:input.row_not_built` and
  write nothing. A reset or an import that keeps the session must say what happens to a playback state's `actions`
  map. LP4-14 builds `file.log.import` and states its reading.
- **Tests.**
  - CT-EV4-14 and CT-PS1-25 on the journal (`rust/c600-durable/tests/ct_ev4_14_playback_crash.rs`).
  - The carrier (`rust/c600-durable/tests/ps1_44_carrier.rs`, `rust/c600-session/tests/recorder.rs`).

## OV-5. Policy table version 1 (chapter 07; LQ2's joint setting)

- **Authority.**
  - Owner, [26 November 2026](../../wiki/decisions/owner-decisions-2026-11-26-lq2.md): LQ2's joint setting, every
    recommended option. Its BND.84 change is a PHS.52 revision that the owner accepted with it.
  - BND.71: the joint setting's result is a versioned policy table and an owner decision record.
  - The integrator's ruling of the same day: chapter 07 is an input of the frozen migration format packet, so its bytes
    stay as they are, and the table goes here.
- **Clauses.**
  - Chapter 07's open items: BND.15, BND.19, BND.26, BND.33, BND.36, BND.55, BND.59, BND.66 and BND.74.
  - The interim reading: BND.54, BND.56, BND.63 and BND.69.
  - BND.84, for `own` and `forked_built_in`.
  - Section 8's own-tool column.
- **Reading.** Policy table version 1 (BND.27's `PolicyTable`). Its identity is the digest of the shipped table.
  - `form`: capability separation (LQ21). `stop_rule`: capability separation, BND.51's third fix.
  - `flow_rule`: on. `admitted`: `own`, `forked_built_in`.
  - `declassifiers`: all four of BND.53 are enabled. These are setup search for a named target, the repair pair, the
    solver's own pick under BND.55, and the admitted author class.
  - `transparent`: the base tier, an enumerated list of shipped functions. Each entry carries the mathematician's
    ruling (BS2, BND.67), and no entry searches, minimises, ranks or selects over twists, words or caps (BND.64). The
    list is written in LP6, and version 1 does not ship before it exists.
  - Capabilities in the solving profile:

    | Class | Reads | Prepare a preview | `display` |
    | --- | --- | --- | --- |
    | `built_in` | Unchanged: the rows its reviewed class lists (BND.57, BND.63) | Unchanged: a word the solver named, and the two exceptions | Rule 6 and DT-J1's filter, unchanged |
    | `own`, `forked_built_in` | The base tier. State-dependent facts and `derive` only in a run that prepares no preview (BND.39) | Yes. The word passes through the admitted-class declassifier, also when an admitted run derived it from the state and it arrived by a draft | Not checked |
    | `imported`, `unknown` | The base tier | No (BND.84, BND.21) | A run that read the state publishes nothing |

    Research output never becomes a preview in a solving session (BND.61). The tool-authoring and research profiles
    are unchanged (section 8; BND.60).
  - Sinks: `preview_word` and `preview_target` follow the table above. `draft`, `workspace`, `file` and `record` store
    the block and refuse nothing on labels alone (BND.26).
  - Classes:
    - An edit never changes a class (BND.19).
    - A `forked_built_in` module has three limits. It is never a fork of a research-tier entry in the solving profile.
      It inherits no declassifier. A fork of the repair list or of setup search is a program, and `PickRecord.fixed` is
      set only for an entry whose digest is in the shipped manifest.
    - A picked word takes the class of the list's producer, and BND.85's traversal enforces it.
  - Static facts:
    - State-independent facts can be read by any run. These are the 36 corrections read per item by name, the certified
      setup tables and the shipped seeds. A shipped entry that returns the correction combination stays out (BND.11).
    - State-dependent facts are N_c with its floor and a piece's domain and height. Only a run that prepares no preview
      reads them.
    - Facts are classed by their information content. A seed with a `derive` or replay row is state-equivalent.
  - Labels: a shown preview names its program and author class, and a refused word shows its reason (ADR-D01.8). The
    `AssistanceSummary` (BND.35) is in the solve record, and no standing badge sits on the solving view.
  - The practice copy is a solving session (BND.15).
  - A preview whose outcome is the solved state is not excluded (BND.8).
  - A 0.4 macro imported through path B (`producer: import`) is not an `imported` tool.
- **What it changes.**
  - No frozen text and no format.
  - BND.84's refusal no longer applies to `own` and `forked_built_in`.
  - The interim reading (BND.56, BND.69) stays in force in code until version 1 ships with LP6's boundary policy
    product (PHS.34).
- **Tests.** These follow the implementation:
  - CT-BND-26 to CT-BND-28, which assert refusal for every program-produced word today;
  - CT-LG3-06 and CT-LG3-07, which also wait for BND.37's class review.

## OV-6. A recording is a marked stretch of the move history (chapter 04; EV4.10 to EV4.13)

- **Authority.**
  - Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), question Q7.2:
    recording stays, as a marked stretch of the history whose two ends can be moved.
  - The rule of [22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-adr-d01-overrules.md): where
    ADR-D01 conflicts with a frozen clause, ADR-D01 wins. ADR-D01 revision 7 changes .2, .14 and .15.
- **Clauses.** EV4.10 (what a recording stores), EV4.11 (what capture takes), EV4.13 (its three uses) and EV4.22
  (`recording.start` and `recording.stop`).
- **Reading.**
  - `recording.start` marks the place in the move history where a stretch begins, and `recording.stop` the place where
    it ends. Both ends can be moved afterwards, also before the start and past the end, with `recording.stretch.set`,
    which also marks a stretch in the history without a recording. The name is asked for at the end, and a stretch
    without a name stays a stretch.
  - A stretch names a first and a last commit of one line of the tree. Its steps are the commits between them, read
    from the history and not stored a second time: commands with resolved arguments, canonical IDs with their
    identities, and the revisions they depend on, as EV4.10 has them.
  - A stretch holds commits only. View steps, queries, refused commands and changes that stand in the second history
    (OV-8) are no part of it. EV4.11's capture of every resolved invocation holds for recordings of the earlier form.
  - A commit that was undone is not in a stretch of the line that stands. It is in one of the branch where it stands.
  - A stretch becomes a macro, a draft or a source, or is played, by EV4.13, EV4.18, EV4.19 and EV4.23 as before.
    Playback stops for every commit.
  - A recording that an earlier build stored stays what it was: it can be read, played and converted, and it cannot be
    edited into a stretch.
- **What it changes.** No frozen text. The stored form of a recording stays the one of OV-4 for the old ones. A stretch
  is one record of the solve, `stretch/<n>`: its name, its first and its last action number, and its line, named by the
  action that opened that line.
- **Tests.** `rust/c600-command/tests/recording.rs`: a stretch and a recording of the same turns convert to the same
  word and the same source; moved ends; a stretch across a step back; old recordings read, played and converted to the
  same bytes as before.

## OV-7. An own library with versions (chapter 03, LB7; chapter 02, LG5)

- **Authority.** Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), question
  Q9.6: an own library with versions.
- **Clauses.** LB7.1 to LB7.5, and LG5.2 to LG5.4 for how an import is resolved.
- **Reading.**
  - An own module may import own modules, beside the shipped ones. In the solver's text the import names the module and
    its version: `import c "cycles@3";`. The program puts the digest of that version in its place before the text is
    parsed, as it does for the names of shipped modules, so manifest, lockfile and run record name digests as before.
  - Every save of an own module makes a new version, counted from 1 for each name. Earlier versions stay.
  - Removing a version puts it aside and never deletes it: its text stays in the archive's folder `removed`, its number
    is never given again, an import that names it is refused and says that it was removed, and the solver can bring it
    back. It is refused while another version or a script that is open uses it. The program cannot look into solves
    that are closed; that is why nothing is deleted.
  - An importer stays on the version that its text names. Taking a newer one is an edit of that text at the solver's
    press, one step of the text's own way back. Nothing moves to a newer version by itself.
  - A shipped name belongs to the shipped module. A circle of imports is refused when the module is saved.
  - Classes: a program is `own` only if every module of its closure is `own`, `forked_built_in` or shipped, and
    `forked_built_in` as before where one of them is a fork. One `imported` or `unknown` module makes the program that
    class. A confirmed copy of a shipped module counts as shipped in this rule, as before. Keeping, renaming or importing a module never improves its class (BND.19).
  - An imported own module has the rights of a script of its class and never those of a shipped module. The policy table
    (OV-5) reads the class of the whole program.
- **What it changes.** No frozen text. The grammar `6cs-1` and the IR `c600-ir-1` stay: a version stands inside the
  quoted name. LB7.4 stays: modules are shared as local files, with no registry and no network.
- **Tests.** `rust/c600-module/tests/{script,kept,origin}.rs`, `rust/c600-overlay/tests/{own,damaged}.rs`: versions,
  circles, classes through a chain of three, a damaged version, a stop at each step of a save.

## OV-8. Commits and other changes have two orders of undo (chapter 04; EV4.15)

- **Authority.**
  - Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), questions Q2.3 and Q6.1:
    a commit is a step of the history, and Ctrl+Z is the puzzle's alone.
  - The rule of [22 November 2026](../../wiki/decisions/owner-decisions-2026-11-22-adr-d01-overrules.md), as for OV-6.
    ADR-D01.14 in revision 7.
- **Clauses.** EV4.15 ("Puzzle and workspace actions share DT-M1 Q4 (a)'s durable undo order") and EV4.21 for the undo
  class of a played workspace step.
- **Reading.**
  - Action numbers stay one durable order for all actions, and an undo carries the action that its hint named and is
    refused when another action superseded it.
  - Which action is next to undo is read from two lists. `session.undo` and `session.redo` step the commits.
    `desk.undo` and `desk.redo` step the workspace actions: the row of steps, macros and their sockets, sets, blocks
    and roles.
  - Some actions stand in neither list: the layers of locks, the locks of orbits and places, Net or Strict, the room and
    the arrangement, and what has its own way back in its place, such as a name or a line of the plan. No undo and no
    redo opens or closes a lock.
  - A new workspace action says in its transaction that it belongs to the second list or to none. An action without that
    word, as in a solve from an earlier build, belongs to the list that it was written for, and a replay reads it from
    there.
  - A text editor keeps its own text undo. The debugger's cursor stays outside both.
- **What it changes.** No frozen text and no format version: the transaction has one optional member more, with two
  values, under the journal's rule that such a member is named only by the actions that have it.
- **Tests.** `rust/c600-command/tests/{history,journal}.rs` and `rust/c600-session/tests/crash.rs`: a solve from before
  replays to the same digest, hints and lists; ten draft edits between two commits; both lists after a reopen.

## OV-9. Policy table version 3 (chapter 07; BND.39, BND.44, BND.47)

- **Authority.**
  - Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), Q9.5 d: one command of the
    solver's own tool, on the standard puzzle, may read the state, work out and prepare a preview; the preview says that
    it read the state; the solver commits.
  - Chapter 07 is a file of the frozen format candidate, so its bytes stay as they are, as for OV-5. ADR-L06.9 and LG3.13
    are amended in place.
- **Clauses.** BND.39, BND.44, BND.47, and OV-5's row for `own`.
- **Reading.**
  - A program of class `own` on 600-cell-Full may both read state-derived data and prepare a preview in one run (owner,
    31 December 2026). Every other class, the jumbling puzzle, and a session whose puzzle the host does not know keep
    BND.39 as it stands. `forked_built_in` is one of them: the owner's words are "own tools", and an edit never changes a
    class (BND.19). An own script that imports a module counts as own.
  - An own entry that uses a function of a module which is neither its own nor shipped, such as a kept copy of a built-in
    one, does not get the exception: it keeps BND.39 as it stands, and the refusal names the module.
  - The exception opens reads of the state alone. Beside a preview such a program reads no outcome of a preview (BND.42),
    no declassifier's result and no observation row of the jumbled solve. The base tier's `out` entries stay out.
  - What the run took in from another tool or an import, and may depend on the state, still keeps its proposal back.
  - The shown preview says it whenever a program that read the state made any part of the word: also in a saved macro, a
    macro of several entries of the history, a part of a word and a draft of several records.
  - In such a run the stop, emission and budget channels of BND.47 are open, and BND.44's "a previewing program has read no
    state" does not hold. The record says so: the preview's block has `read_state: yes`, and the shown preview says that
    its program read the state.
- **What it changes.** No frozen text and no format. The policy identity changes (BND.27, BND.28). Version 2 stays
  loadable, with its identity and its verdicts, for the records that name it.
- **Tests.** The `v3_` tests of `rust/c600-check/tests/policy.rs` and `rust/c600-module/tests/ov5_host.rs`,
  `an_entry_policy_crosses_with_the_run_and_never_admits_by_itself` of `rust/c600-runtime/tests/protocol.rs`,
  `an_approval_under_an_earlier_table_runs_in_the_child` of `rust/c600-runtime/tests/ct_ev1_08_process.rs`,
  `a_script_with_imports_is_checked_under_the_hosts_own_table` of `rust/c600-module/tests/script.rs`,
  `a_word_with_a_part_of_a_program_that_read_the_state_always_says_so` of `rust/c600-command/tests/macros.rs`,
  `an_import_gives_a_script_no_right` of `renderer/bridge/editor/tests/imports.rs`, and
  `renderer/bridge/editor/tests/reads_and_prepares.rs`.

## OV-10. Reads in portions (chapter 07; OV-5's base tier)

- **Authority.** Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), Q11.3 a:
  scripts read too much data in portions, for observation only.
- **Clauses.** The reads of the rows `positions` and `labels`, and of the observation rows `covers`, `heights`,
  `rim_summary`, `straddlers` and `units`, in OV-5's base tier. No new row, no new syntax.
- **Reading** (owner, 31 December 2026).
  - Each of these rows also takes a record with `from` and `limit` (and `cap` where the row names a cap): a place, and at
    most how many entries, 1 to 4,096. The answer has one field more, `next`: where the next portion begins, or -1 after
    the last one. The order is fixed: pieces and slots by number, caps by ID, poses by key, units by smallest member.
  - A run reads one revision, so its portions hold every entry once.
  - A command that reads `positions` or `labels` in portions observes only, on both puzzles: it prepares no preview and
    returns or writes no word. OV-9's exception does not reach it. The five observation rows keep that rule as they had it.
  - The rule is of one run. A value's block says that its program read the state, and not that it read in portions, so a
    host that hands such a value with its block to another run could not tell the two apart. The program hands no value of
    one run to another: each run has a store of its own, and a parameter is filled by the solver alone.
  - `height_counts` and `nu` have a fixed, short answer and take no portion. `repair_list` stays out of the base tier.
- **What it changes.** No frozen text and no format. Table version 3 names the two rows in `in_portions`; version 2 has no
  such key, and its rows and verdicts stay: a run under it gets, for a read in portions of any of the seven rows, the
  refusal that such a read got before there were portions.
- **Tests.** `v3_a_read_in_portions_is_for_observation_only` of `rust/c600-check/tests/policy.rs`,
  `v2_a_read_in_portions_is_refused_as_before` of `rust/c600-module/tests/ov5_host.rs`,
  `portions_skip_and_repeat_nothing` of `rust/c600-tools/tests/positions_row.rs` and `rust/c600-jumble-tool/tests/rows.rs`,
  and `renderer/bridge/editor/tests/reads_in_portions.rs`.

## OV-11. A run stands at its limit (chapter 01; KN7.7, KN7.10, KN5.18)

- **Authority.**
  - Owner, [31 December 2026](../../wiki/decisions/owner-decisions-2026-12-31-second-picks.md), Q9.7 a: at the step limit the
    run stands still, and one press of the solver gives it as much again; it does not lose what it has.
  - Chapter 01 is a file of the frozen format candidate, so its bytes stay as they are, as for OV-5. ADR-L08.2 and ADR-L08.3
    are amended in place.
- **Clauses.** KN7.7, KN7.10, and KN5.18 for a run that stood.
- **Reading** (owner, 31 December 2026).
  - A script's run in the program that reaches its own budget of steps, or the host's safety stop, stands there with all
    that it has. It takes no steps, no time and no lock, and turning, saving and closing go on.
  - One press of the solver gives it one share: as many steps again, or as much time again. Nothing else gives one: no
    timer, no repeat of a press, and no press that was meant for an earlier question.
  - Each share is one more explicit grant. The run's summary counts the shares of steps, and the end that the program keeps
    counts both kinds. A repeat with the same number of shares of steps stops at the same place. A share of time is no part
    of the reproducibility key, as the safety stop is none.
  - Kernel cost, memory, output and the budget that a script sets for a part of its own get no share, and end as before.
  - The solver's stop is the no. The run then ends as KN7.10 cuts it off, with the same code, and nothing half done.
  - A turn or an undo does not end a run that has stood. The run keeps the revision that it read. The revision check refuses
    its word, and what it only shows is told as of the older state. It reads nothing of the newer one: a later read of the
    session's journal is refused. A reset, another solve, another mode and closing end the run.
  - One program runs at a time, so at most one stands.
  - A view that the program itself draws, a replay and a step in the debugger, a check, a build and a job of the research
    session end at their limit as before.
- **What it changes.** No frozen text and no format. The protocol between the program and its runtime process is version 5.
- **Tests.** `rust/c600-run/tests/shares.rs`, `rust/c600-runtime/tests/shares.rs`, the `stood` tests of
  `rust/c600-command/tests/run_preview.rs`, and `renderer/bridge/editor/tests/shares.rs`.
