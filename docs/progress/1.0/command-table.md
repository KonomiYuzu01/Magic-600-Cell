# H-08 Command table and layer boundaries

Status: **frozen at LP3 (chapter 12, PHS.53)**. The merge of the command-table freeze pull request is LP3's frozen candidate, on which the owner signs off C10 ([LP3 exit decisions](../../wiki/decisions/owner-decisions-2026-11-20-lp3-exit.md)). An item marked OPEN is not frozen, and a later change goes through PHS.52. The table joins the signed 3 October dispositions and carries DT-M1's fix-first items 2 to 4 and the [22 October answers](../../wiki/decisions/owner-decisions-2026-10-22-dt-m1.md). The owner answered LQ1 to LQ21 on [6 November 2026](../../wiki/decisions/owner-decisions-2026-11-06.md). The owner accepted the language ADRs and froze the language architecture on [15 November 2026](../../wiki/decisions/owner-decisions-2026-11-15-freeze.md). The design line remains closed.

- **CM.1 [D]** [build_command_table.py](build_command_table.py) builds [command-table.json](command-table.json) from its retained rows, the signed join, [command-rows-jumbling.json](command-rows-jumbling.json), [command-rows-language.json](command-rows-language.json), [command-rows-design.json](command-rows-design.json), [command-rows-commit.json](command-rows-commit.json), [command-rows-research.json](command-rows-research.json), [command-rows-lp4.json](command-rows-lp4.json), [command-rows-d02.json](command-rows-d02.json), [command-rows-28a.json](command-rows-28a.json), [command-rows-28b.json](command-rows-28b.json), [command-rows-28c.json](command-rows-28c.json) and [command-rows-round.json](command-rows-round.json). The stored table has 242 commands: 152 retained-purpose and DT-M1 rows, 16 jumbling additions, seven language additions (the six of 6 November and LP3's record write `workspace.set`, CM.17), 18 ADR-D01 additions (CM.19), five ADR-D01 commit rows (CM.20), LP5's 11 research panel rows of `command-rows-research.json` (six queries, three file rows and two workspace rows with undo `none`; ordinary additions after the LP3 freeze under the owner's decision of 23 November 2026, item 3.1, `docs/wiki/decisions/owner-decisions-2026-11-23-lp4-lp5-start.md`) LP4's six document rows (CM.21), ADR-D02's word commit (CM.22), the setup slot's two rows (CM.24), K2's two rows of the program's own settings (CM.25), its row of the solver's words on a record (CM.26), its row of the record as a file (CM.27) and the 20 rows of the round of the ADR changes (CM.28), with six existing rows amended by the jumbling delta, two notes by the language delta, seven rows by the commit delta, the three log rows by LP4's delta and the undo class of seven rows by the round's delta. It has `final: true` and equals a fresh default build. Nine service registrations (CM.16), 30 bridge reads (CM.18) and nine kernel rows (CM.23) are separate. `--draft-without-jumbling` builds the 152-row base with `final: false` for isolated checks. `final: true` marks a non-draft build; equality with a fresh default build and the delta checks show completeness. It is not an architecture approval. The working forms are HANDOFF H15.

```text
python -B docs/progress/1.0/build_command_table.py
python -B docs/progress/1.0/test_command_table.py
python -B docs/architecture/1.0/language/closure/check_closure.py --packet p2a
```

The builder also accepts `--delta <path>`, repeatable and applied in order in place of the default pair, and `--out <path>`. It validates everything in memory before writing one output file. It writes UTF-8 LF bytes. Importing the builder and running the tests write nothing, including bytecode.

- **CM.2 [D]** [command-join.json](command-join.json) has one record for each of the 556 signed decisions, including each numbered split part. It records source rows and a digest of the signed decision, the commands serving its purpose, or `outcome: none` with a reason. No `delete` or `automate` decision contributes a command. A coarse inventory row can occur in several split parts; its other commands do not automatically belong to each part. A command carries every contributing decision and the sorted set of their dispositions. An empty disposition list denotes a new DT-M1 row with its own source, not an undecided 0.4 disposition.

The source census reproduces DT-M1 E1: 377 keep/redesign decisions have a key, button, menu, command, mouse or control entry. Of those, 268 carry legacy command IDs and 109 are mapped individually. Six of the 377 are routing or reporting obligations rather than invocable commands: U4-010, U4-032, U4-063, U4-064, U6-047 and U6-048. Each has its own `none` reason; none is silently dropped or reclassified. Across all 556 decisions, 493 map to commands and 63 have a stated non-command host or a signed delete/automate disposition.

- **CM.3 [D]** [command-aliases.json](command-aliases.json) is the versioned candidate alias table for H12 and PS3.3 to PS3.8. Version `en4-2026-11-05.3` covers the 270 raw legacy IDs carried by retained user-entry decisions, plus the deleted planner ID. Its 211 pattern groups implement E1's nine normalization patterns; these are the measured groups for this draft, rather than a claim that the earlier estimate of about 205 was exact. Every raw spelling remains explicit, including `NativeWorkbench.KeyAction:` spellings. Alias targets are purposes with arguments, not newly invented commands per legacy key.

The content digest is SHA-256 over the entire alias object except `content_digest`: UTF-8 JSON, recursively sorted object keys, array order retained, compact comma/colon separators, `ensure_ascii=false`, no trailing newline. Migration pins both `version` and `content_digest` from this file. An alias with missing captured object data remains unresolved. A legacy parameter such as an axis number or list row cannot be invoked before it is resolved to its absolute object. Action hints, previews, checked files and user-action tokens are fresh invocation guards; none is migrated as permission. Undo/redo aliases name only `session.undo` or `session.redo` and acquire a fresh `ActionHint` and token. Dispatch by action class is internal (CM.5). Twist bindings migrate by the exact old word, never by the spelling of T3 or its inverse.

Old bank-scoped bindings have no target scope under DT-M1 K6. Preserve their raw bank, command and arguments as unresolved, install no active binding, and require an explicit checked rebind. Bank-switch aliases also have no target; the command join records their retained purposes under the new anchor or command access. `functions-toggle` reaches the palette, not a Functions bank. The alias candidate still requires the integrator's semantic review and migration vectors; its checksum proves identity, not correctness.

Every required target argument must have a literal entry in `arguments`, a named `name: ...` resolution requirement in `requires`, or a nonempty acquisition rule in `invoke_requires`. A trailing `?` on the row's type marks an optional input. General prose supplies no binding; the builder rejects any missing required argument for every alias. `review` binds a resolved draft or pinned word, explicit requested `fields` and positive `max_chunk` from the checked binding or solver invocation, and acquires a fresh snapshot with `kernel.snapshot.open(current)` under LI.11 for each invocation. Missing fields or chunk limit remain unresolved, with no implicit defaults. `filter-apply` submits a `FilterPreviewRef` under KN0.9/LI.41, without presentation or pending word-preview dependence. Undo/redo hint acquisition supplies the corresponding direction under LI.9.

- **CM.4 [D]** A build refuses unknown inventory IDs, duplicate command IDs, values outside a vocabulary, a missing decision or split part, a changed signed-source record, a command on a delete/automate decision, a missing non-command reason, a missing alias, or an invalid alias digest or target. It refuses repeat outside CM.6's allowlist, a commit outside the commit lane, inconsistent preview/gate fields and a live/draft twist or timer row that violates CM.7. H2's delta refusals apply: adding an existing ID, amending a missing ID, an incompatible `expect`, two amendments of one field unless the later one's `expect` names the value that it changes, an invalid value, or a missing delta without the draft flag. An addition supplies every H2 field and its explicit argument schema; an amendment supplies nonempty `expect`, `set` and `source`, includes its full argument schema and cannot rename an ID (CM.15). Lane targets, service registrations and bridge reads are checked under CM.13, CM.16 and CM.18. The draft flag and a delta cannot be combined. Removing U4-069/3 fails coverage even while U4-069/1 and /2 remain.

## 1. The six layers

[LI.3 and LI.4](layer-interfaces.md) define ownership and call paths: shell to command layer to engine, with engine-coordinated store transactions. Results pass through the view model and renderer adapter. The right-hand column names the boundary output.

| Layer | Owns | Must not | Boundary output |
|---|---|---|---|
| **Engine** | Mathematics: the model, legal moves, effects, protection checks, previews, names and residuals. It is proven equal to 0.4 by the differential oracle. | Hold UI state, read the clock for decisions, or write files. | Results with an evidence state (`verified`, `recorded`, `unknown`, `unchecked`), typed errors, and the availability of each command |
| **Session store** | The journal, checkpoints, workspace (drafts, macros, worksheets, keymaps, filters) and preferences, plus migration import. One transaction per commit (R-06). | Interpret mathematics; write a response while holding the session lock (R-15). | Revisions (`state`, `workspace`, `protection`), durable command receipts, recovery after a crash |
| **Command layer** | Command IDs, gates, preview rule, undo class, lanes, routing and job handling. It is the only entry for anything that changes state, workspace or files. | Grant permission from a cached availability hint, or have a second path that skips a gate (R-05, R-07). | One `invoke(command_id, args)` with a receipt, and revision-bound availability under KN5.8 and H5 |
| **View model** | What every panel shows: selections, the forecast in view, filter results and inspection. It is built from engine snapshots and revisions. | Call the engine synchronously on the UI thread (R-14); keep its own copy of the puzzle state. | Observable view state; it updates only when its inputs change (R-19) |
| **Shell** | Layout, panels, motion, focus and input routing (keys, pointer, onscreen keyboard), following the layout specification and keyboard model from the design track. | Change state except through the command layer; enable a control the engine says is unavailable. | Command invocations; view and camera state for the renderer |
| **Renderer** | Drawing of 259,800 stickers, the frame and overlays; picking from a screen point to a sticker. The renderer line owns backend selection. | Change or relabel mechanical state; present an uncommitted value as the session state. Identified previews and derived display plans are allowed under CM.8. | Frames, pick results, device-loss reports (R-17) |

Rules that cross the layers (R numbers refer to [requirements-from-screening](requirements-from-screening.md)):
- **Commit outcome is separate from refresh.** A committed command is never reported as failed. "Applied, display out of date" is its own state (R-02).
- **Durable command identity.** A retried command keeps its ID and is committed at most once ([1.0 architecture V03.5](../../architecture/1.0/10_V1_ARCHITECTURE.md), proposal).
- **Typed errors.** The error categories are those of the architecture V06 proposal: input, unverified reference, protection, stale, cancelled, resource limit, consistency, unknown outcome, auth and busy. Each category has its own continuation. A hard failure is never shown as a low score.
- **Three things the shell never merges:** evidence state, score and permission.

## 2. Command row format

| Field | Meaning |
|---|---|
| `id` | A stable dotted ID, for example `operation.execute`. Keys, buttons, menus and scripts all name this ID. |
| `label` | A working name; the final wording comes from the design track. |
| `kind` | `commit` uses the atomic commit/history path, including named undo/redo. `workspace` changes drafts, protection, macros or preferences. `view` changes presentation. `query` is read-only. `file` writes an export. `app` controls the process, a job or clipboard output. |
| `inventory` | The top-down inventory rows it serves. |
| `gates` | `protection`, `fresh_preview`, `fresh_filter_preview`, `confirm` (explicit scope confirmation), `model_match`, `file_check` (the same checked file digest). Word and filter freshness use their separate predicates (CM.14). `not_busy` is absent. |
| `lane` | One of H5's `commit`, `exclusive`, `latest_wins`, `program`, `view`, `none`. Admission and revision-change behavior belong to H5 and KN7.2, not another definition here. |
| `lane_target` | Required on `view` and `latest_wins` lanes: exactly one of `arg`, `view` or `control`, resolved before admission (CM.13). |
| `preview` | `none`, `required` for a word preview, or `filter` for a filter result (CM.14). |
| `undo` | `journal`, `workspace`, `layout` or `none` describes the recorded action class. Each undo/redo entry dispatches the inverse by its target action (CM.5). |
| `contexts` | Coarse reachability: `any`, `puzzle`, `solve`, `operation`, `keyboard`, `filter`, `macro_base`, `editor`. These do not override C2's input routing or grant permission. |
| `repeat` | True only for the named camera, list-movement and preview-scrub rows in CM.6. |
| `job` | Runs as a cancellable job; the shell stays responsive. |
| `key_0_4` | The 0.4 binding, for reference only. 1.0 keys come from the keyboard model (G6). |
| `disposition` | Sorted distinct dispositions of all contributing decisions; only `keep` and `redesign`, or an empty list for a new row. |
| `decisions` | Generated `{decision, disposition}` contributors from the many-to-many join. |
| `arguments` | Named invocation inputs. Object references are absolute and model-bound. Type names are row-level requirements for EN4's signatures, not a new frozen type schema. Every commit requires a fresh `UserActionToken` under ONE.4. |
| `slot_map` | `preserve`, `rebind`, or `by_target`. Only `grip.rebind` installs a new map. Only shared session undo/redo uses `by_target`: a journal inverse preserves the map; a workspace inverse restores one only if the recorded target changed it. |
| `action_guard` | On undo/redo, `action_hint`: both fields of LI.9/LI.26's `ActionHint` enter the request and token binding. |
| `source`, `note` | Authority for the purpose and any row-specific constraint. Delta amendments also retain `amendment_sources`. |

H15 additions and amendments carry explicit argument schemas (CM.15). The builder defaults only `slot_map` to `preserve` on added rows. No commit token or mathematical input is inferred from an omitted schema.

- **CM.5 [D]** `session.undo` and `session.redo` are the undo/redo entries of the move history. Two more pairs step a history of their own each: `layout.undo` and `layout.redo` the layout history (CM.20), `desk.undo` and `desk.redo` the desk history (CM.28; ADR-D01.14); `undo_dispatch.layout` and `undo_dispatch.desk` name them, and there is no other undo entry. A new action of a row whose undo class is `workspace` is a step of the desk history. `workspace` stays in `classes` because an older journal's workspace actions stand in the move history, and `session.undo` still takes them back. What follows is the shared pair. Both are ungated commit rows with `slot_map: by_target`, `action_guard: action_hint` and arguments `hint: ActionHint`, `token: UserActionToken`. LI.9 and LI.26 own the hint and inverse protocol. `undo_dispatch.entry` names those two rows, `classes` is `[journal, workspace]`, and dispatch by the recorded target class is internal. Both hint fields enter the request and token binding: order 42 may target action 41; if action 43 lands first, that hint is refused as `KN5:stale.undo_superseded`. Undo of a recorded rebind restores its recorded map, returns `committed`, preserves puzzle head/hash and advances workspace versions. A journal inverse preserves the map. R-05's original permission path still applies, including confirmation before releasing protection. A running query or program is not a busy gate. Commit/undo cancels jobs that read replaced dependencies; file jobs finish (LI.25, LI.26). A second commit in flight is refused as `KN5:busy.commit_in_flight`, without queueing or replay (Q6(a)). These are table contracts, not measured admission or inverse execution.

The old busy-bearing rows now have lanes. Commit rows use `commit`; `session.resume` uses `exclusive` for recovery. `session.scramble` and `operation.phase.edit` use `none` for atomic workspace edits, with reasons in their notes. No running-job exclusion is restored through a renamed gate. Availability consumes KN5.8 and H5: the hint grants nothing and invoke rechecks it. The overlay, program/view lane and terminal receipt protocol is in the layer interfaces.

- **CM.6 [D]** The repeat allowlist is exactly `camera.rotate`, `camera.zoom`, `list.move`, `view.preview.scrub`. In particular `macro.add`, `operation.preview`, `object.inspect` and all toggles do not repeat. `view.preview.scrub` is the single scrub entry for retained and jumbling solver-word previews. It takes the preview ID, literal `WordPosition` and revision pin, and runs as a cancellable view job. A newer request for its lane target supersedes unfinished scrubs (LI.23); hidden scramble prefixes remain inaccessible (JI.31). `validate_bindings` consumes explicit `routing`, `command` and optional `repeat` fields from a supplied binding table: capture/text entries reach no command; list entries reach only `list.move`, `object.inspect` or `list.row.copy`; global entries use the same row and gates. A binding cannot enable repeat on a non-repeating row. G6 has not supplied actual key letters or a binding table, so the tests exercise synthetic bindings and make no claim about a shipped key map, IME or focus handling.

- **CM.7 [D]** C7 is settled: timer start/stop are workspace rows with no journal entry or undo; a live twist is `twist.apply`, and a draft twist is `operation.phase.append_twist`, with workspace undo and no live protection gate. The complete draft's preview reports protection and execute enforces it (CM.14). `bank.select` becomes `grip.anchor.set`, `grip.capture` becomes `grip.rebind`, and `bank.functions.toggle` has no row. Structure and saved-set commands remain because the named 0.4 units are redesign decisions, including U4-065, U4-066, U4-069/1 to /3, U4-070, U4-072, U4-074, U4-037 and U5-051.

- **CM.8 [B]** The renderer never adopts an uncommitted value as authoritative session state. ONE.62's two named exceptions remain: an engine preview object, identified as a preview; and a derived state, identified by a display plan naming its derivation and base. EV3.4 additionally keeps the plan's base and the value's lineage distinct, and retains the derived digest, level and reachability reference. Neither display assigns a new session revision or grants commit permission. For example, a plan based on revision 7 displaying a derived value leaves the authoritative head and revision at 7. Its appearance remains for the design line and p6; this clause does not choose a layout.

- **CM.13 [D]** Every `view` or `latest_wins` command lane has a nonempty `lane_target` with exactly one key. `arg` names a declared `ViewId` argument; `view` names a fixed ViewId; `control` names a session control target. LI.22 and LI.23 own resolution, request binding and supersession. Rows with a `view` argument use it. Other built-in view rows use their own command ID as the stable session control target, including phase selection, scrub and toggles; the release check uses `jumble.release.check`. No layout or physical control is selected. Camera rotate and zoom for session S and view V resolve the same target and supersede unfinished work; a request for view W has a different target and can run independently. Missing targets, multiple keys, empty values and arguments that do not name a ViewId fail the build.

- **CM.14 [D]** `operation.preview` has no protection admission gate. It can complete with a protection-conflict verdict; `operation.execute` retains its protection gate and refuses that commit. An inadmissible word prefix still creates no preview (ONE.33, KN5.9). `preview: required` holds exactly when `fresh_preview` is a gate. `preview: filter` holds exactly when `fresh_filter_preview` is a gate, and both belong only to `filter.apply`. Filter freshness uses the submitted `FilterPreviewRef` and KN0.9's predicate through LI.41; it requires no pending word preview or presentation. At unchanged filter dependencies it is current even with no word preview; a changed dependency yields `KN5:stale.filter_preview`. The builder refuses mismatched gate/preview forms or a filter gate on another row. These checks verify metadata, not engine freshness evaluation.

- **CM.15 [D]** Every delta addition and amendment supplies a full, nonempty `arguments` object of named type descriptors. An omitted or empty schema fails; `apply_delta` cannot turn it into an empty schema or token-only row. Commit schemas explicitly include `UserActionToken`. JI.32 and JI.33 own the jumbling inputs: immutable snapshots, named caps, pinned letters, correction IDs and preview positions. `snapshot: StateRef` consumes JI.4; `PinnedMenuLetter` refers to JI.3/JI.35's identity/order/contract-pinned exact letter, not a key or unpinned index. Correction references carry JI.13's catalogue pin and explicit construction ID. The `macro` input of `macro.add` accepts one pinned macro, word or correction reference. The `draft` input of check/preview accepts one resolved draft or pinned word. `operation.check` also names its snapshot, requested fields, chunk limit and optional unit/cap; JI.7, JI.11 and JI.14 define those inputs. Budgets and grants remain in LI.5's common envelope. Two `jumble.straddlers` bindings at snapshot S7, chunk limit 32 and caps 0 and 1 have different argument digests and request bindings under LI.5/LI.19. The builder keeps the required argument names independently of the generating delta. For every addition and amendment, the tests remove each required argument while keeping its schema nonempty; each mutant must be refused, including `jumble.on` reduced to only `token`. These are row-level type requirements, not a new byte format or a runtime validator.

- **CM.16 [D]** Top-level `services` contains nine registrations with exactly `id`, `kind`, `caller`, `lane`, `clauses` and `note`. `kind` is `service` or `continuation`; `caller` is `runtime`, `host` or `both`; `lane` uses the table vocabulary. A service has no key, alias, availability or undo entry, grants nothing and does not enter C1's command count. IDs are unique and cannot collide with commands. The registrations are `kernel.snapshot.open`, `kernel.snapshot.close`, `kernel.stream.next`, `kernel.value.retain`, `kernel.value.release`, `kernel.outcome`, `kernel.job_result`, `kernel.undo_hint` and `language.publish_view`. The stream continuation keeps its admitted invocation and lane without new admission. Scheduled view publication finalizes its original invocation; standalone publication uses the resolved ViewId under LI.25. The annex's `requires` resolves these as services or continuations and `jumble.observe` as a command (KI.1, KI.16); naming a missing ID in `requires` fails its check.

  `kernel.undo_hint` takes the session/epoch and `direction: undo | redo`, returning one `ActionHint` or `none`
  for that direction as LI.9 defines. The annex's signature and walks consume that service; no extra command is added.

- **CM.17 [D]** H-08's workspace rows at the LP3 freeze (owner, 20 November 2026:
  [LP3 exit decisions](../../wiki/decisions/owner-decisions-2026-11-20-lp3-exit.md)).
  - `workspace.set {record: Text, payload: Json, provenance: ProvenanceBlock}` is M6's record write, a language
    addition: lane `none`, no gate or preview, any context, undo `workspace`. It writes the named record's payload and
    provenance block as one durable action; the workspace revision and the record's version advance, and the state,
    the preview slot and the jobs stay (KN5.18, KN5.23). Its undo and redo are workspace inverses (LI.26). The host's
    provenance reader checks the block at the write (PS1.16), and a program may not invoke the row
    (`LG3:capability.not_granted`). The row has the form `c600-command`'s draft row has, so the command layer keeps
    it unchanged. OPEN: `payload: Json` is not frozen; the record payload's typed forms (a work sheet, a saved set, a
    layer predicate, a filter reference) are named where they are built, and a typed payload is a later change under
    PHS.52.
  - Undo (LB7.2: a workspace-changing operation forms an undoable action). The rows that save or write a named object
    the workspace holds (LB7.1) have undo `workspace`, as their siblings `keymap.save`, `filter.edit`, `filter.preset`
    and `structure.filter.compose` have: `worksheet.save` (CT-LB7-01), `macro.save`, `set.save`, `filter.save` and
    `structure.layer`. Eight workspace rows keep undo `none`, each for a stated reason: `session.timer.start` and
    `session.timer.stop` (CM.7, EV4.21); `recording.start`, `recording.stop` and `recording.play`, whose capture and
    playback state is outside the undo order while each played step keeps its own row's class (EV4.20 to EV4.22);
    `operation.preview.cancel`, since a preview slot is no workspace object and a reuse needs a fresh preview
    (LB7.2); and `grip.select` and `input.destination.set`, input routing that the shell owns (section 1) and the
    workspace does not hold, which give a receipt and no undo target, as a view row does (EV4.21).
  - `set.save` takes the optional `replace: Bool?` beside `members`, `kind` and `name`, an amendment in the
    language delta (U1-057: replacing a named set stays explicit; LP2's pull request 337). A save under a name
    that holds a saved set is refused with `KN5:input.saved_set_exists`, and the saved set is kept, unless the
    invocation carries `replace: true` (chapter 13 section 9).
  - `session.new` takes the optional `puzzle: jumble-off|jumble-on?` beside `session`, an amendment in the language
    delta (owner, 24 December 2026: a new session asks Standard or Jumbling). Without it the new solve is of the
    standard puzzle.

- **CM.18 [D]** Top-level `reads` lists the rows a program reads through a host bridge at the LP3 freeze (KN2.3,
  KN2.4, LG2.8; owner item 7 of the [LP3 exit decisions](../../wiki/decisions/owner-decisions-2026-11-20-lp3-exit.md)).
  A program writes `read_snapshot<T>("<id>")` or `read_snapshot<T>("<id>", argument)`. A read is not a command or a
  service: it has no key, alias, lane, availability or undo entry, grants nothing and does not enter C1's count.
  - Each row has exactly `id`, `puzzle`, `level`, `argument`, `answer`, `fields`, `tariff`, `codes`, `clauses` and
    `note`. `puzzle` is `Full`, `jumbling` or `both`, and `level` follows KN2.4. Every Full read is at `labels`
    (`effect` reads no state; chapter 03 types the orbit catalogue as Full labels). The jumbling reads `nu`,
    `correction_set_check`, `correction_lookup`, `sticker_test` and `label_checkpoint` are at `labels`, the other
    fourteen at `poses` (JI.6 to JI.13). `journal` answers in both modes at level `none` (KN4.3).
  - `replay` and `protection` keep one name each, with one entry per puzzle and level: Full at `labels`, jumbling at
    `poses`. No other name repeats, and a name for both puzzles has no single-puzzle entry. The reads
    `structure.compare`, `filter.preview` and `structure.layer` share a name with their command rows and stay
    separate entries; a read ID cannot collide with a service.
  - `answer` is the type a program declares. `fields: all` means `T` has exactly the answer's fields, in any order:
    `journal`, every Full read except `effect`, and the three jumbling end tests. `fields: subset` means `T` declares a
    nonempty subset of the served fields: `effect` and the other jumbling reads, whose `answer` is the type LP3's
    library (C8) reads them with from a wider served record. On the Full bridge a `Nat` field may be declared `Int`,
    and no field carries a display qualifier. `types` names the shared argument form `Recipe`.
  - Order: the host prices the read first and refuses a malformed argument there, and on the Full bridge a declared
    type it does not serve, at the cost of the read's step only. The run then charges the tariff and the host
    answers; a refusal after the charge keeps it. A jumbling tariff counts passes of 177,120 units, one per piece.
  - `codes` lists once the refusals every read shares (`every`) and those of each puzzle's bridge: a retained read
    with Jumble on, a jumbling read with Jumble off, and the jumbling bridge's identity and state-hash checks. A row
    lists only its own codes, and a kernel refusal a read passes through is named in its note.
    `LG3:capability.not_granted` refuses a read the run's bridge does not serve; `setups` is served only with a
    certified table (BND.1). Every code is registered in chapter 13 section 5.
  - The rows are table contracts for the bridges' draft rows at the freeze, not a bridge, a measured cost or a
    profile grant. OPEN: where a jumbling bridge serves a field under another name than JI.6 to JI.13 give (for
    `straddlers`, `certificates` and `status`), the row keeps the served name, and a rename is a later change under
    PHS.52.

- **CM.19 [D]** ADR-D01's 14 workspace and 4 view rows in [command-rows-design.json](command-rows-design.json) are ordinary additions after the LP3 freeze under the owner's decision of 22 November 2026, item 3 ([ADR-D01 and the frozen clauses](../../wiki/decisions/owner-decisions-2026-11-22-adr-d01-overrules.md)), not PHS.52 changes and not part of `013900ff`; they are data only, with no gate, no preview, no job, no commit row and undo `none`, since ADR-D01.14 puts design-profile changes in a layout history whose rows come with the later commit work (item 4). CM.20 gives them that history.

- **CM.20 [D]** ADR-D01's commit rows in [command-rows-commit.json](command-rows-commit.json) are ordinary additions and amendments after the LP3 freeze under the owner's decision of 22 November 2026, item 4, not PHS.52 changes and not part of `013900ff`.
  - Layout history (ADR-D01.14). `layout.undo` and `layout.redo` are commit rows with the shared undo rows' form (LI.9's `ActionHint`, a user-action token, no gate) and the undo class `layout`, which only they reach; `session.undo` and `session.redo` reach `journal` and `workspace` as before, and neither history reaches the other's steps. The table's `undo_dispatch.layout` names the pair. A step is a completion of a workspace row whose undo class is `layout`: the 13 design-profile rows of CM.19 other than `explore.set`; `keymap.edit`, `keymap.defaults`, `keymap.save`, `keymap.name` and `file.keymap.apply`, which leave the move history (this supersedes CM.17's mention of `keymap.save` as a sibling); and `work.layout.set` and `work.layout.reset`, which become workspace rows so that a named workspace is applied, undone and reset to its shipped preset in the layout history (ADR-D01.38). Since the round of the ADR changes a new action of these two stands in no history (CM.28). No view row changes kind, so `arrangement.apply` is not added. `keyboard.disclosure.set` stays in the move history. A layout step, undo or redo journals as the workspace transactions and undo or redo transactions of LI.26 already do, with the row naming the history, so the journal draft and the migration format do not change. Camera and view-filter steps are not journaled and stay outside both histories.
  - Explore state (ADR-D01.39). `explore.set` keeps its CM.19 form. While it is on, every commit row but `layout.undo`, `layout.redo`, `desk.undo` and `desk.redo` is refused before its token is spent; a run may turn it only inside a command the solver invoked, and never ends a pause the solver set, since the state may only pause commits; a restart clears it. A journal that gives an undo, a redo or a layout step to a run does not reopen intact. Its refusal code is a draft until chapter 13 registers it.
  - Multi-step rollback (ADR-D01.15; the integrator's ruling of 22 November 2026). `session.rollback {hint, token}` rolls the move history back or forward to the state just after a target action, from LI.9's `ActionHint` whose target names that action (0: the session's start). One press is k ordinary `session.undo` or `session.redo` steps, each its own transaction with its own admission and receipt under the command ID `{gesture}#{i}/{k}`, where the gesture is the press's command ID, so that a reopen tells a gesture cut at j of k from a whole one by the step IDs alone (R2-5; owner, 23 November 2026, decision 4.2); the layer adds the gesture, step i and the count k (`gesture`, `step` and `of`) to each step's arguments, and a press that carries them, or whose command ID would give steps that name no gesture (an empty ID), is refused (`KN5:input.argument_form`); the argument-aware availability hint refuses the same arguments. So the journal gains no action kind, the format does not change, and every span has one encoding with no branch transition. The token binds the hint and the state and protection revisions as `session.undo`'s does, and a raced hint is `KN5:stale.undo_superseded`. The layer holds the writer for the whole gesture and stops at the first step that does not commit, reporting j of k. Each step takes `session.undo`'s permission path under the protected set in force when it runs, and the press's `confirm` confirms every release in the span (LI.26). The press answers with the last landed step's receipt, with the refusal when no step landed, or with `unknown_outcome` when a step's fate is unknown. A crash leaves a complete prefix of steps, which a retry finds by LI.30's lookup of the step IDs before it presses again as a new gesture; there is no all-or-nothing across a crash, since an atomic span would change the frozen format (FP.31, FP.36). A reopen admits under the row only undo and redo steps, as a live gesture writes them: step 1 under a gesture ID no earlier action or gesture used, and each later step right after the step before it, with the same k, in the same epoch; step 0, i above k and the older form `{gesture}#{i}` name no step. A press under a gesture ID whose gesture has steps is refused (`KN5:input.command_id_reused`) whatever its k. LI.30's lookup reads only the steps the layer wrote, so an ordinary command whose ID looks like a step is none, and a new press ends the report of the gesture before it. The history dock groups the steps by gesture. It is a commit row, so no run or recording reaches it, and the explore state pauses it. It has no default key.
  - Partial undo (ADR-D01.15). `session.undo.partial {entry, move, token}` is a live commit with `twist.apply`'s checks: no preview, a token bound to the state and protection revisions, the head hash and the protection gate under the policy in force. It steps back inside the head's journal entry, a commit or a partial undo of one, so that the entry's first `move` literal moves stay applied; its recipe is the inverses of the undone moves, last first. It journals as FP.31's `retained_move` whose row and request name the entry and the move, so it needs no new action kind and rewrites nothing, and `session.undo` undoes it as any commit. An entry that is not the head, or a move that is not an applied move, has no eligible target (`KN5:stale.undo_superseded`). It has no default key.
  - One-key preview-and-commit (ADR-D01.12). `operation.preview.commit {draft, token}` commits the solver's own macro in one press. The draft is a record only, `{"record": name}`, resolved as `operation.preview` resolves one, so in a solving session the host's provenance reader admits it (KN5.26); an inline recipe is refused (`KN5:input.argument_form`), so no keymap a script supplies commits a word the solver never kept. The record must hold a value the solver kept with `workspace.set`: a value that a job's completion, a recording or a work sheet load wrote is refused (`KN5:input.named_object_invalid`) until the solver keeps it, and a reopen refuses a one-key commit that no kept record holds. The press builds the macro's preview at the head, which replaces the pending preview (ADR-D01.9), and checks it as `operation.execute` checks a presented one: the token's state and protection revisions, the preview's dependencies, the head hash and the protected orbits under the policy in force. It journals as the commit of that preview, an FP.31 `retained_move`. A failed recheck leaves the preview pending and uncommitted, and a record that does not resolve builds none. It is a commit row, so no run or recording reaches it, and the explore state pauses it. A twist's one-key commit is `twist.apply`, and ADR-D01.12's commit of a preview's prefix is not built here. The settle interval (ADR-D01.9) does not hold the press: it replaces the pending preview with the solver's own kept macro and commits that, so it never commits a preview the solver has not seen. It has no default key: the solver binds their own macros.
  - Replacing a shown preview (ADR-D01.9). It adds no row: it changes what `operation.preview` and `operation.execute` answer. The run of a command the solver invoked may replace the preview the solver is shown (ADR-D01.9 answers KN5.12, so the 18 November refusal `KN5:capability.preview_shown` stays only for a run's cancel of a shown preview). The replacement takes a new preview ID when it builds (KN5.11) and names the preview the solver saw (`replaced` in its summary), which the preview view marks; a replacement of an unseen replacement keeps that mark. The mark is the preview the solver last saw until an action of theirs ends it: a preview built into a slot that a run emptied by cancelling its own replacement keeps it, and a blank frame, a lost presentation or a frame drawn by a user stage does not end it. The replaced preview can no longer be committed. A press of the commit key on the replacement is refused before its token is spent (`KN5:busy.preview_settling`, a draft code) until a settle interval has passed since the first frame that shows it; a presentation that ends and starts again waits again. This applies to every replacement of a shown preview, the solver's own preview key included, and to every preview a run prepared, which the solver did not ask for, also in an empty slot or over a preview they had not seen. The interval is a draft of 250 ms until Look Lab tunes it; the host sets it and gives the layer its clock. It is not an availability gate, since it ends with the clock and not with an action. A recording never replaces a preview: a run inside a `recording.play` job is refused with `LG3:capability.not_granted` while a preview is pending. `operation.preview.commit` does not wait, since the solver's press names their own record.

- **CM.21 [D]** LP4's rows in [command-rows-lp4.json](command-rows-lp4.json), the delta before ADR-D02's, are ordinary additions and amendments after the LP3 freeze under the owner's decisions of 23 November 2026 ([LP4 and LP5 start](../../wiki/decisions/owner-decisions-2026-11-23-lp4-lp5-start.md); ADR-D01 revision 5, accepted at A7), not PHS.52 changes and not part of `013900ff`. LP4-14 builds them in the command layer behind the host's document service (`c600_command::Documents`), which `c600-session` implements over `c600-log` and the editor services; without that service each answers `KN5:input.row_not_built`, as before.
  - Documents (ADR-D01.79, .84). `file.document.new {kind: log | script | notebook}` and `file.document.close {document, discard?}` are app rows; `file.document.open {file}`, `.save {document}` and `.save_as {document, destination}` are file rows on no lane; `file.document.compile {document}` is a query job on the exclusive lane. None takes a token, has a gate or a preview, or makes an undo entry: they change no live state. The live session is the first document, `session`, always open; it does not close, and `app.exit` saves it without a prompt. A dirty document closes only with `discard`. A compile result is bound to the SHA-256 of the bytes it compiled (revision 6, R-2), and only a log whose compile passed is bound to its saved state. Default keys come with the keymap; none comes from 0.4.
  - The log rows (ADR-D01.82). `file.log.check` keeps its form (a query job on the exclusive lane with `model_match`) and is the import's file check: its result names the file and the SHA-256 of the bytes it checked. `file.log.export` keeps its form. `file.log.import {checked, token}` stays the commit with the `file_check` and `confirm` gates and the journal's undo, and is no longer a job: it commits a plan the check made. Both gates come before the token is spent. It writes a recovery checkpoint of the live session first, then commits the log's saved state as one retained move (FP.31's `retained_move`, so the journal and the migration format do not change) whose word is the legal witness from the head back to the session's start and along the log's line; so `session.undo` returns to the state before the import, and a reopen replays it. It derives under the protected set and the policy in force, so an import that would move a protected orbit is refused with the protection code. It keeps the current preferences: the log's are recorded, never applied. It stops every playback state with `KN7:cancelled.revision_replaced` and empties its action map, so no playback resumes against action numbers from before the import.
- **CM.22 [D]** ADR-D02's word commit in [command-rows-d02.json](command-rows-d02.json), the last delta, is an ordinary addition (finding D02-01 of ADR-D02's build review: a whole-only repair committed as separate twists; ADR-D01.12, revision 6), not a PHS.52 change and not part of `013900ff`. It is a delta of its own because the closure's P7 manifest pins the jumbling delta.
  - `jumble.word.commit {letters, revision, post, orbits, token}` commits the word the solver picked, such as a three-twist repair from `jumble.repair.list` (the 17 October exception), whole: one journal transaction of the draft kind `jumble_word`, which one `session.undo` takes back and one `session.redo` applies again. `letters` is a non-empty list of `jumble.twist.menu`'s `cap` and `letter`; `revision` is the head revision the preview was built at; `post` is the final state's pose digest; `orbits` is the protected set the preview was judged under.
  - Before any write the layer checks Jumble on, the revision, each letter's resolution at its cap as `jumble.twist.menu` resolves it, the protected set, the word's protection under the policy in force and the final digest. A failure leaves the state, the journal and the revision unchanged. The journal keeps the letters' rotation records in order under `rotations`, a field only `jumble_word` carries, so older journals read unchanged. The row runs only on the solver's action, through a user-action token, and never picks, ranks or completes a word.
- **CM.23 [D]** H-08's amendment at the syntax and IR freeze ([freeze packet](language-ir-freeze-packet.md), section
  1.6): top-level `kernel_rows`, beside `reads`, lists the IR's kernel rows, the typed calls whose index is a level
  or a goal and whose answer is a tower type, which CM.18's row form does not fit. Each row has `id`, `grant`
  (`read`, or `derive` and `resolve` for their own rows), `index`, `puzzles` (the index values each puzzle's host
  serves), `arguments`, `answer`, `tariff` and `bound` per puzzle, `codes` beyond the shared refusals, `clauses` and
  `note`, and optionally `extra_arguments`. The stored list is the packet's appendix A, nine rows; the build checks
  the row form, the levels and goals each puzzle holds, chapter 13's codes and that no ID is a command's, service's or
  read's. The tariffs are draft prices; LQ2's policy table (OV-5) is LP6's work.
- **CM.24 [D]** The setup slot's two rows (ADR-D01.68) stand in [command-rows-d02.json](command-rows-d02.json) beside CM.22's row. They are ordinary additions, not PHS.52 changes and not part of `013900ff`.
  - `setup.search {for: target | wanted}` is a query on no lane: it answers for the place the solver names, the Target or the Wanted piece's present place, with rows in a neutral order. It changes nothing and picks no row.
  - `setup.row.use {row}` is a workspace row with the workspace's undo: the row the solver picked and its inverse go into Prepare and Cleanup around the macro in Core, as one draft change. It fills no empty Core and commits nothing.
  - Until the layer builds them, both answer `KN5:input.row_not_built`. Neither has a default key.
- **CM.25 [D]** K2's two rows of the program's own settings (SM-01, SM-12; owner, 25 December 2026) stand in [command-rows-28a.json](command-rows-28a.json). They are ordinary additions, not PHS.52 changes and not part of `013900ff`.
  - `sound.set {cue: all | id, on, level?}` turns all sound or one cue on or off. The level, 0 to 10, belongs to `all` only.
  - `reward.set {occasion: all | first_insertion | first_block | orbit | whole, on}` shows or hides the small mark of an occasion. The completion entry, the counts and the record stay.
  - Both are workspace rows on no lane with the layout history's undo, as `motion.preset.set` is. The window carries them out for the solver's hand only and keeps them in `settings.json`, not in a solve. Neither has a default key.
- **CM.26 [D]** K2's row of the solver's words on a record (SM-03; owner, 25 December 2026) stands in [command-rows-28b.json](command-rows-28b.json). It is an ordinary addition, not a PHS.52 change and not part of `013900ff`.
  - `solve.record.note {record: CompletionRecordRef, text}` keeps a text of at most 2,000 characters on a solve, `{"solve": Nat, "entry": null}`, or on a step of it that finished an orbit, `{"solve": Nat, "entry": Nat}`. An empty text takes the words away. `session.completion` reads the record of the same reference.
  - The record is of the line of the solve that stands (ADR-D01.16), `line`; while the solve is finished where the solver is, it is of their own line, and the record of a step is of the line with that step. `tried` says beside its `turns` how many turns only other lines have, the hidden ones among them.
  - It is a workspace row on no lane without an undo: the words are in no history, so a write of them leaves the redo of the turns as it was. The text before stays readable with the record. Only the solver's hand writes them, no program reads them, and no log has them. It has no default key.
- **CM.27 [D]** K2's row of the record as a file (SM-03, SM-11; owner, 25 December 2026) stands in [command-rows-28c.json](command-rows-28c.json). It is an ordinary addition, not a PHS.52 change and not part of `013900ff`.
  - `file.solve.record.export {record: CompletionRecordRef, destination, words}` writes the record of a solve, or of the stretch that ended with a step that finished an orbit, as one JSON document. It is a job on the exclusive lane, as `file.log.export` is, and asks the same question about a file that is there.
  - The file is of the moment when the row was admitted. It has no text that the solver typed unless `words` is true: then it has the words on the record and the names of the macros, and the answer says how many texts those are. It lists the ten macros of the most commits and says how many others there are (`macros_omitted`). It never has a path, a name of a document or of the solve, or a time of day. It has no default key.
- **CM.28 [D]** The 20 rows of the round of the ADR changes (owner, 31 December 2026) stand in [command-rows-round.json](command-rows-round.json), the last delta. They are ordinary additions, not PHS.52 changes and not part of `013900ff`. They are the seat of the round's packages, made once: each package fills the rows of one subject. Ctrl+Alt+Z and Ctrl+Alt+Y are the keys of `desk.undo` and `desk.redo`; no other row of the round has a default key. All but the two rows of a claim are the solver's hand only. A row that its package has not built yet answers `KN5:input.row_not_built`.
  - The desk history (ADR-D01.14). `desk.undo {hint, token}` and `desk.redo {hint, token}` are ungated commit rows with LI.9's `ActionHint`. They step the history of the row of steps, macros, roles and records: the new actions of the rows whose undo class is `workspace`. The transaction of such an action says where it stands in one optional member, `"history": "desk"`, or `"history": "none"` for an action that stands in no history. A replay goes by that member and not by this table: an action without it keeps the history that its row had in the table of 222 rows, so an older journal's workspace action stays a step of the move history. A step, an undo and a redo journal as the workspace transactions of LI.26 do. The two keys were those of `layout.undo` and `layout.redo` (CM.20), which have none now: the window steps that history by its buttons and by the palette. The two rows have the undo class `none`: they are the entries, not steps.
  - Rows that lose their undo class. No undo or redo opens or closes a lock, so a new action of `protection.orbit.set`, `protection.orbit.unlock`, `protection.position.protect`, `protection.position.release` and `protection.policy.set` stands in no history. Neither does a new action of `work.layout.set` and `work.layout.reset`: a change of the room or of the arrangement is taken back by bringing back the stored one (ADR-D01.14, revision 7). One use of `work.layout.set` stays a step of the layout history: the run of a script that the window keeps, whose data have no mark of an arrangement by hand, because the undo of that step writes the files back. A prepared change that a script gives and the solver confirms follows the same rule: one that sets only the arrangement, the layout in use or the stored layouts, stands in no history. It is kept in the record `overlay/layout`, apart from the changes of the keys and the look in `overlay/change`, so it ends no step of theirs, and an undo or a redo of such a step leaves the later arrangement as it stands. The seven rows change their undo class and their note, and nothing else.
  - Branches. `session.branch.open {at, name?, token}` is a commit with the journal's undo. `session.branch.name {line, name}`, `.take {line}` and `.drop {line, on}` are workspace rows without an undo. A line is named by the number of the action that opened it, which never changes: the first commit that leaves the older line, or for the first line of a solve the action that began the solve (0 for the first solve of a session). An empty name takes the name away; `on: true` hides the line and `false` shows it again. `session.branch.select` stays as it is, and its `JournalHeadRef` is the number of the action that it goes to.
  - Goals and stretches. `solve.goal.begin {name, done?}`, `.name {goal, name}`, `.end {goal}` and `recording.stretch.set {stretch?, line, name, first?, last?}` are workspace rows without an undo. The program sets, judges and completes no goal. Without `stretch` the row marks a new one; with neither `first` nor `last` the mark goes away, and no step with it.
  - Lock layers. `protection.layer.save {layer?, name, holds, on}`, `.switch {layer, on}` and `.remove {layer}` are workspace rows without an undo: no undo or redo opens or closes a lock. Their gate is `confirm`, and the layer asks only where something is let go, as `protection.orbit.set` does.
  - The plan. `solve.plan.set {plan}` is a workspace row without an undo, and the program proposes nothing in the plan. `solve.plan.take {plan, orbit, tool, buffers}` takes over what the plan says for an orbit; it is a workspace row with the workspace's undo and the gate `confirm`. `PlanEdits` is a list of at most 64 edits, `{"set", "orbit", "to"}`, all of which are made or none: `set` is `note`, `tool`, `buffers` or `aside` for one orbit, and `order`, `tomorrow` or `told` without `orbit`; `to: null` takes it away. The orbit that is taken over is the first of the solver's order that is neither finished nor put aside, and the layer asks only where a Target or a buffer is let go. The result of the row names the plan, the orbit and the tool; nothing is prepared, run or locked. Where the solver works on that orbit already and takes the tool alone, the row completes without an action in any history.
  - Next (ADR-D01.63, revision 7). `target.next.set {piece, destination}`, `target.next.clear {bookmark}` and `target.next.activate {bookmark}` are the three rows of the table of 222, built in this round with the gates and the undo that they have there. There is one Next in a solve, the record `solving/next`, and `BookmarkRef` is `{"record": "solving/next", "version": Nat}`. Activating it is one step: the orbit of the piece where that is another one, the pair as the Target, and no Next. Only the solver's hand reaches the three rows.
  - Macro sockets (ADR-D01.68, revision 7). `macro.socket.set {macro, sockets}` is a workspace row with the workspace's undo.
  - Documents. `file.box.set {document, shelf?, pinned?}` is a workspace row without an undo; the shelves are the five of the solve's box (ADR-D01.79). `file.log.summary {file}` is a query job on the exclusive lane as `file.log.check` is, without a gate.
  - Claims (ADR-D02.44, revision 7). `research.claim.make {claim, origin?}` and `.edit {claim, edit}` are workspace rows without an undo, for the research host. They are called as the other research rows are (ADR-D02.1): by the researcher and by a script of the research panel. A script also starts the check of a claim: `research.check.run` with `claim/<id>` as its `group`, and no other check; the claim's page and list say `started_by: script` beside the verdict then. These three are the only durable actions that a run makes. A run of the solving or the tool-authoring profile calls none of them. The version in the reference is the claim's revision, and putting a claim away is an edit.
  - `GoalRef`, `StretchRef`, `LayerRef`, `PlanRef` and `ClaimRef` have the form of `MacroRevisionRef`, `{"record": Text, "version": Nat}`. `LayerMembers`, `PlanEdits`, `SocketList`, `ClaimText` and `ClaimOrigin` are a JSON object or list of at most 256 KiB until the package that builds the row narrows it.

## 3. What the table shows now

| Kind | Commands | Examples |
|---|---|---|
| workspace | 105 | phases, buffers, intents, blocks, protection, lock layers, macros, macro sockets, keymaps, timer, recordings, record writes, words on a solve, names of branches, goals, marked stretches, the plan, the box of documents, claims, design profile, sound and marks, panels, palette, explore, named layouts |
| view | 47 | panels, cycle modes, inspection, display controls, camera, further views, preview view, A/B wipe, history dock |
| query | 47 | check, a log's summary, preview, setup search, buffer analyser, recommendations, structure, filter counts, document compile |
| commit | 23 | execute, live twist, shared undo and redo, layout undo and redo, desk undo and redo, partial undo, multi-step rollback, one-key commit, mode crossings, menu twist, word commit, new solve, reset, log import, checkpoint save/restore, branch opening and selection, practice copy |
| file, app | 20 | exports, a solve's record, backup, resume, stop a job, exit, clipboard, documents (new, open, save, save as, close) |

These counts come from the stored final table, with the 11 rows of `command-rows-research.json` (two workspace, six query and three file rows) the six rows of `command-rows-lp4.json` (two app, three file and one query row) the three rows of `command-rows-d02.json` (one commit, one query and one workspace row) the two workspace rows of `command-rows-28a.json`, the workspace row of `command-rows-28b.json`, the file row of `command-rows-28c.json` and the 20 rows of `command-rows-round.json` (16 workspace, three commit and one query row), and exclude the nine services and the 30 bridge reads. The row list below is checked against that same table. A commit row identifies an admission and transaction path; it does not imply that every such row changes puzzle labels. All labels and collateral remain present regardless of view filters.

Eleven top-down inventory rows remain in `not_commands`. That historical index does not replace the per-decision coverage check. The retained units behind old browser controls are mapped by purpose even where the separate browser infrastructure is deleted.

| Command ID | Kind | Lane |
| --- | --- | --- |
| `session.new` | commit | commit |
| `session.resume` | app | exclusive |
| `session.timer.start` | workspace | none |
| `session.timer.stop` | workspace | none |
| `session.scramble` | workspace | none |
| `session.reset` | commit | commit |
| `session.undo` | commit | commit |
| `session.redo` | commit | commit |
| `session.checkpoint.save` | commit | commit |
| `session.checkpoint.restore` | commit | commit |
| `session.report` | query | none |
| `file.log.export` | file | exclusive |
| `file.log.check` | query | exclusive |
| `file.log.import` | commit | commit |
| `file.keymap.export` | file | none |
| `file.keymap.check` | query | none |
| `file.keymap.apply` | workspace | none |
| `file.document.new` | app | none |
| `file.document.open` | file | none |
| `file.document.save` | file | none |
| `file.document.save_as` | file | none |
| `file.document.compile` | query | exclusive |
| `file.document.close` | app | none |
| `solve.open` | view | view |
| `operation.phase.select` | view | view |
| `operation.phase.edit` | workspace | none |
| `operation.cleanup.from_prepare` | workspace | none |
| `operation.check` | query | exclusive |
| `operation.preview` | query | exclusive |
| `operation.execute` | commit | commit |
| `operation.preview.cancel` | workspace | none |
| `job.stop` | app | none |
| `operation.new` | workspace | none |
| `operation.reuse` | workspace | none |
| `view.forecast.select` | view | view |
| `view.cycle.mode` | view | view |
| `view.effect.scope` | view | view |
| `view.local` | view | view |
| `view.global` | view | view |
| `target.next.activate` | workspace | none |
| `target.next.set` | workspace | none |
| `object.inspect` | view | view |
| `object.actions` | view | view |
| `object.inspect.clear` | view | view |
| `view.entry_slots` | view | view |
| `buffer.assign` | workspace | none |
| `buffer.analyse` | query | exclusive |
| `block.add_current` | workspace | none |
| `block.add_home` | workspace | none |
| `intent.set` | workspace | none |
| `view.residuals` | query | none |
| `view.findings` | view | view |
| `orbit.switch` | workspace | none |
| `view.recommendations` | query | exclusive |
| `view.names` | view | view |
| `macro.base.open` | view | view |
| `macro.select` | view | view |
| `macro.add` | workspace | none |
| `worksheet.save` | workspace | none |
| `worksheet.load` | workspace | none |
| `macro.compare` | query | exclusive |
| `endgame.configure` | workspace | none |
| `macro.save` | workspace | none |
| `macro.variant.create` | workspace | none |
| `protection.policy.set` | workspace | none |
| `protection.position.protect` | workspace | none |
| `protection.position.release` | workspace | none |
| `protection.orbit.unlock` | workspace | none |
| `keyboard.toggle` | view | view |
| `grip.select` | workspace | none |
| `twist.apply` | commit | commit |
| `twist.inverse.toggle` | view | view |
| `input.destination.set` | workspace | none |
| `grip.anchor.set` | workspace | none |
| `grip.rebind` | workspace | none |
| `keymap.edit` | workspace | none |
| `command.find` | view | view |
| `camera.rotate` | view | view |
| `filter.open` | view | view |
| `filter.preview` | query | none |
| `filter.apply` | workspace | none |
| `display.frame.toggle` | view | view |
| `display.adaptive.toggle` | view | view |
| `display.adjust` | view | view |
| `view.reset` | view | view |
| `structure.find` | query | none |
| `structure.compare` | query | none |
| `structure.layer` | workspace | none |
| `view.cell_views` | view | view |
| `camera.center` | view | view |
| `set.save` | workspace | none |
| `operation.phase.append_twist` | workspace | none |
| `workspace.reset` | workspace | none |
| `session.branch.select` | commit | commit |
| `session.history` | query | none |
| `session.completion` | query | none |
| `session.practice` | commit | commit |
| `file.session.backup` | file | exclusive |
| `file.proof.export` | file | exclusive |
| `file.certificate.export` | file | exclusive |
| `file.macro.export` | file | exclusive |
| `file.macro.check` | query | exclusive |
| `file.macro.import` | workspace | none |
| `app.exit` | app | none |
| `app.reconnect` | app | exclusive |
| `help.open` | view | view |
| `work.surface.show` | view | view |
| `work.surface.close` | view | view |
| `work.layout.set` | workspace | none |
| `work.layout.reset` | workspace | none |
| `work.fullscreen.toggle` | view | view |
| `transient.close` | view | view |
| `list.move` | view | view |
| `list.row.copy` | workspace | none |
| `camera.zoom` | view | view |
| `view.preview.scrub` | view | view |
| `view.local.configure` | view | view |
| `display.references.set` | view | view |
| `display.mode.set` | view | view |
| `object.copy` | app | none |
| `object.locate` | view | view |
| `target.current.set` | workspace | none |
| `target.next.clear` | workspace | none |
| `target.frame.set` | workspace | none |
| `block.reference.set` | workspace | none |
| `block.remove` | workspace | none |
| `protection.orbit.set` | workspace | none |
| `grip.behavior.set` | workspace | none |
| `grip.frames` | query | none |
| `grip.rotations` | query | none |
| `grip.members` | query | none |
| `keymap.defaults` | workspace | none |
| `keymap.save` | workspace | none |
| `keymap.name` | workspace | none |
| `keyboard.disclosure.set` | workspace | none |
| `filter.edit` | workspace | none |
| `filter.preset` | workspace | none |
| `filter.save` | workspace | none |
| `filter.load` | workspace | none |
| `structure.select` | workspace | none |
| `structure.adjacency` | query | none |
| `structure.vertex` | query | none |
| `structure.filter.compose` | workspace | none |
| `macro.replace` | workspace | none |
| `macro.metadata.set` | workspace | none |
| `macro.filter` | query | none |
| `macro.library.check` | query | exclusive |
| `macro.compose` | workspace | none |
| `macro.operand.set` | workspace | none |
| `macro.reference.check` | query | exclusive |
| `endgame.choices` | query | none |
| `endgame.check` | query | exclusive |
| `reference.set` | workspace | none |
| `worksheet.compare` | query | exclusive |
| `view.cycle.select` | view | view |
| `view.cycle.page` | view | view |
| `view.reason` | view | view |
| `view.journal.delta` | query | none |
| `jumble.on` | commit | commit |
| `jumble.off` | commit | commit |
| `jumble.twist.menu` | commit | commit |
| `jumble.word.commit` | commit | commit |
| `setup.search` | query | none |
| `setup.row.use` | workspace | none |
| `sound.set` | workspace | none |
| `reward.set` | workspace | none |
| `solve.record.note` | workspace | none |
| `file.solve.record.export` | file | exclusive |
| `session.branch.open` | commit | commit |
| `session.branch.name` | workspace | none |
| `session.branch.take` | workspace | none |
| `session.branch.drop` | workspace | none |
| `solve.goal.begin` | workspace | none |
| `solve.goal.name` | workspace | none |
| `solve.goal.end` | workspace | none |
| `recording.stretch.set` | workspace | none |
| `protection.layer.save` | workspace | none |
| `protection.layer.switch` | workspace | none |
| `protection.layer.remove` | workspace | none |
| `solve.plan.set` | workspace | none |
| `solve.plan.take` | workspace | none |
| `macro.socket.set` | workspace | none |
| `file.box.set` | workspace | none |
| `file.log.summary` | query | exclusive |
| `research.claim.make` | workspace | none |
| `research.claim.edit` | workspace | none |
| `desk.undo` | commit | commit |
| `desk.redo` | commit | commit |
| `jumble.twist.append` | workspace | none |
| `jumble.survey` | query | exclusive |
| `jumble.observe` | query | exclusive |
| `jumble.straddlers` | query | exclusive |
| `jumble.certificate.inspect` | query | none |
| `jumble.release.check` | query | latest_wins |
| `jumble.covers` | query | exclusive |
| `jumble.repair.list` | query | exclusive |
| `jumble.nu` | query | exclusive |
| `jumble.corrections.check` | query | exclusive |
| `jumble.correction.lookup` | query | none |
| `jumble.checkpoint.check` | query | exclusive |
| `jumble.scramble` | workspace | exclusive |
| `view.open` | view | view |
| `view.close` | view | view |
| `recording.start` | workspace | none |
| `recording.stop` | workspace | none |
| `recording.play` | workspace | program |
| `recording.convert` | workspace | none |
| `workspace.set` | workspace | none |
| `theme.select` | workspace | none |
| `theme.tune` | workspace | none |
| `token.override.set` | workspace | none |
| `token.override.reset` | workspace | none |
| `density.preset.set` | workspace | none |
| `type.scale.set` | workspace | none |
| `motion.preset.set` | workspace | none |
| `motion.reduced.set` | workspace | none |
| `panel.mount` | workspace | none |
| `panel.unmount` | workspace | none |
| `radial.edit` | workspace | none |
| `palette.pin` | workspace | none |
| `palette.alias` | workspace | none |
| `explore.set` | workspace | none |
| `view.preview.open` | view | view |
| `view.pin` | view | view |
| `view.compare.wipe` | view | view |
| `history.dock.mode` | view | view |
| `layout.undo` | commit | commit |
| `layout.redo` | commit | commit |
| `session.undo.partial` | commit | commit |
| `operation.preview.commit` | commit | commit |
| `session.rollback` | commit | commit |
| `research.archive.inventory` | query | none |
| `research.claims` | query | none |
| `research.check.report` | query | none |
| `evidence.word` | query | none |
| `research.runs` | query | none |
| `research.obligations` | query | none |
| `research.archive.import` | file | program |
| `research.check.run` | workspace | program |
| `research.run.reproduce` | workspace | program |
| `research.bundle.export` | file | program |
| `research.obligation.export` | file | program |

The bridge reads (CM.18), in the table's order:

| Read | Puzzle | Level | Fields | Clauses |
| --- | --- | --- | --- | --- |
| `positions` | Full | labels | all | KN2.4 |
| `labels` | Full | labels | all | KN2.4 |
| `effect` | Full | labels | subset | KN2.4 |
| `protection` | Full | labels | all | KN2.4, LB2.1 |
| `replay` | Full | labels | all | KN2.4, KN2.7 |
| `setups` | Full | labels | all | BND.1, LB2.1 |
| `structure.compare` | Full | labels | all | KN2.3, LG2.8 |
| `filter.preview` | Full | labels | all | KN2.3, LG2.8 |
| `structure.layer` | Full | labels | all | KN2.3, LG2.8 |
| `orbits` | Full | labels | all | KN2.3, LB2.1 |
| `journal` | both | none | all | KN4.3 |
| `heights` | jumbling | poses | subset | KN2.4, JI.6 |
| `height_counts` | jumbling | poses | subset | KN2.4, JI.6 |
| `replay` | jumbling | poses | subset | KN2.4, JI.10 |
| `word_check` | jumbling | poses | subset | KN2.4, JI.11 |
| `protection` | jumbling | poses | subset | KN2.4, KN1.11 |
| `nu` | jumbling | labels | subset | KN2.4, JI.13 |
| `correction_set_check` | jumbling | labels | subset | KN2.4, JI.13 |
| `seam_facts` | jumbling | poses | subset | JI.7, JI.8 |
| `rim_summary` | jumbling | poses | subset | KN2.4, JI.6 |
| `covers` | jumbling | poses | subset | KN2.4, JI.12 |
| `correction_lookup` | jumbling | labels | subset | JI.13 |
| `classify` | jumbling | poses | subset | KN2.4, JI.6 |
| `survey` | jumbling | poses | subset | KN2.4, LB3.5 |
| `straddlers` | jumbling | poses | subset | KN2.4, JI.6 |
| `units` | jumbling | poses | subset | JI.9 |
| `repair_list` | jumbling | poses | subset | KN2.4, JI.12, BND.2 |
| `sticker_test` | jumbling | labels | all | KN2.4, LB3.2 |
| `retained_checkpoint` | jumbling | poses | all | KN2.4, LB3.2 |
| `label_checkpoint` | jumbling | labels | all | KN2.4, LB3.2 |

## 4. Use by the design track

- **Greybox layouts (G1):** every control in a greybox names a command ID. A layout passes the reachability check when every kept command is reachable in it.
- **Keyboard model (G6):** keys bind to command IDs and contexts. A key in `editor` context never reaches a puzzle command. Repeat is allowed only where `repeat` is true.
- **Flow scripts:** a core flow is a sequence of command IDs. The script measures steps, pointer travel and time on each layout.
- **Pointing needs (H-05)** return to the engineering track as the commands that need a pick target (`object.inspect`, `grip.select`, `twist.apply`, `camera.rotate`, `camera.center`).

## 5. Open points

The old points 1 to 4 are settled in this draft: code-only purposes have explicit join records; timers have no journal/undo; structure stays; live and draft twists have separate rows (CM.2, CM.7). Point 5 belongs to p2b's availability contract and its independent plan check. H3 to H5 are consumed as the integrator's working forms, not new owner decisions.

- **CM.9 [B]** `twist.apply` keeps protection and has no preview. Charter S4's preview applies to a draft step, a macro and any word (ONE.78; owner, 6 November 2026, decision 10).
- **CM.10 [D]** The 22 October answers remain in force for now: Q1(a)'s physical grip block, fixed chords and prefixes; Q2(b)'s position bindings except office-character undo/redo; Q3(a)'s transported slots and frames; Q4(a)'s shared action order; Q5(a)'s revision-job cancellation; Q6(a)'s busy refusal; Q7(a)'s four seats pending XM1; Q8(a)'s first in-place refusal message; Q9(a)'s learning-step disclosure; and Q10(a)'s additional H-03 motion rows. Other options remain recorded in DT-M1. This packet selects no key letters, motion timing or UI design. If XM1 reopens Q7, the owner decides and p1's input delta changes; resolved absolute rotations and the retained join still apply.
- **CM.11 [D]** XM2 to XM5 have only the table-level evidence below. They do not claim a running engine, a key router, a journal replay or measured latency. Workspace undo of a rebind restores its recorded map under Q4(a); it cannot compute a new map from camera or focus. LI.26 supplies the workspace action protocol.

| Experiment | Headless table check now | Still required; owner of the work |
| --- | --- | --- |
| XM2 | Camera, filter, twist and focus-command rows preserve `slot_map`; only rebind installs a new map; shared session undo/redo can restore the target workspace action's recorded one. An unauthorized map-writing row is refused. | Digest trace through real camera/filter/twist/focus events and undo of rebind; EN4 router and session implementation. |
| XM3 | Undo and redo carry `ActionHint`, the `action_hint` guard and `KN5:stale.undo_superseded`; removing the guard or either hint binding fails. | Land action 43 after hint {order:42,target:41}, invoke that hint, observe the stale error and unchanged state/workspace; p2b and the session implementation. |
| XM4 | Live commit and both shared undo/redo entries use `commit`, preview uses `exclusive`, undo has no gates, and held mutation keys cannot repeat. | B-004 atomic admission with a running query, concurrent pointer/key submissions and job cancellation (file jobs finishing); candidate engine. Real burst gaps and commit latency require the owner's machine. No thresholds or timings measured here. |
| XM5 | Live/draft rows take the same absolute cap and exact rotation types; aliases retain source spellings and require resolution of relative parameters. | All input routes over all 59 menu items per grip, and equal journal hash under two key maps; p1's exact menu delta, G6 routing and the engine's replay fixture. |

- **CM.12 [D]** The final table includes the real jumbling and language deltas under H15. Integration still reconciles the other packets' layer signatures, overlay/availability protocol, migration vectors and derived-display trace. The integrator refreshes the format packet's alias pin to `en4-2026-11-05.3` and its current digest under CM.3's profile. The two base rows without 0.4 contributors (`list.row.copy`, `view.preview.scrub`) all 16 jumbling additions and all seven language additions cite their explicit newer sources. Independent semantic review of the handwritten join and aliases remains required. G6's real binding table must be passed to `validate_bindings`; K6's prefix, duplicate and layout-conflict checks and Windows IME/focus-release tests require that implementation. These are open verification inputs, not new design-table topics.

After integration the integrator runs the following. The final-table test always reads the real deltas and requires `final: true`; it never overwrites the table. The example fixture is never used to build the stored final table.

```text
python -B docs/progress/1.0/build_command_table.py
python -B docs/progress/1.0/test_command_table.py
python -B docs/architecture/1.0/language/closure/check_closure.py --packet p2a
```

The atlas reads the retained fields. Its banner states this draft, and it does not display the join or lane fields. After a table change run `python -B docs/progress/1.0/atlas/build.py`.
