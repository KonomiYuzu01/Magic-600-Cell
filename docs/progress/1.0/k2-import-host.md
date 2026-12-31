# K2: the host's half of "Import from 0.4"

Built on 31 December 2026 in `renderer/bridge/host/src/lifecycle/import.rs`, over `c600-import`'s pipeline
(`rust/c600-migrate/src/import.rs`). It closes LP6-15 below the window. The menu row and its words are another package.

## What must never happen

Written before the code. The tests in `renderer/bridge/host/tests/import.rs` name these numbers.

| No. | Never |
| --- | --- |
| N1 | A byte, a time or a name in the 0.4 folder changes, whatever ends the import. |
| N2 | A part of a solve stands at the new place, or anything is left beside it or in the temporary folder: after a stop at any step, a refusal, a write that fails or a full disk. |
| N3 | The new solve differs from the head of the 0.4 solve in a label or a protected orbit, or offers an undo to before the import. |
| N4 | An import has no receipt or two, or its receipt says other than what stands on the disk. A stop that comes too late says so. |
| N5 | The open solve is changed, closed or made to wait. |
| N6 | Anything that is there is replaced, or a solve is made in the 0.4 folder, in the open solve or in a research session. |
| N7 | A foreign or damaged file, or a solve that 0.4 has open, gives a solve. |
| N8 | The same solve is imported a second time without the solver's word. |
| N9 | Something is told as taken over that the new solve only keeps in its record. |
| N10 | Anything in the temporary folder is removed that no import made, or that a running import has. |

## The calls

All answer at once; one worker thread does the work. C# has them in `HostLibrary.Import.cs`.

| Call | Request | What it does |
| --- | --- | --- |
| `m6h_import_look` | `{"source": path}` or `{}` | Looks at a file or folder in place of the look before it. `{}` ends that one. It copies and converts as an import would, and publishes nothing. |
| `m6h_import_start` | `{"source", "session"?, "menu"?, "again"?}` | Gives the import's number. Without `session` the solve gets a folder in the user's folder of solves; without `menu` it takes the open solve's twist menu, and with no solve open `menu` is required. |
| `m6h_import_state` | none | `m6h_answer` gives `{"version": 1, "look", "import"}`, each null when there is none. |
| `m6h_job_cancel` | owner 4 | Stops the import. `m6h:job.too_late`: the solve is taking its place, and the receipt tells the end. |

- **`look`**: `{"source", "state": "running", …progress}`, then `{"source", "state": "ready", "kind", "solves", "more"}`. `kind`
  is `solve` (a 0.4 folder or its `session.sqlite3`), `folder` (solves one level below, 64 at most, then `more`) or `none`.
- **A solve**: `{"folder", "code", "why", "item", "head", "commits", "turns", "protected", "items", "same"}`. `code` and `why`
  are null when it can be imported. 0.4's `commits` lead to the head, with `turns` in them. `same`: earlier imports of it.
- **`items`**: rows `{"item", "kept", "names"}`. `kept` is `solve` (only `head` and `protection`), `record` (converted, and kept
  in the new solve's record alone) or `copy` (only in the copy of the 0.4 file that the record holds). `item` is the converter's
  family: `recipes` (the history), `checkpoint`, `macro`, `preferences`, `filters`, `workspace`, `key`, `events`, `meta` and others.
- **Progress**: `{"part", "done", "total", "commits"}` over `copy`, `convert`, `publish`, `build`, `place`; a look has two parts.
  `commits` is `{"done", "total"}` of the whole part, which `publish` replays twice, or null when it replays none.
- **`import`**: `{"job", "source", "state": "running" | "stopping", …progress}`, then `{"job", "source", "state", "session", "code",
  "why", "origin", "solve"}` with the state `made`, `refused`, `cancelled` or `unknown`. `origin` is `{"generation", "package",
  "source", "head"}`, as the new solve's record (FP.28: `active` and `objects/`) says it.
- **The receipt**: source `job`, `row` null, the job's number, `args` `{"source", "session"}`. The outcome `no_effect` means that
  the solve stands in `session`, since the open solve did not change; otherwise it is `refused`, `cancelled` or `unknown`.

## The codes

| `why` | Code | Meaning |
| --- | --- | --- |
| `none`, `foreign`, `damaged`, `model`, `item` | `PS1:input.persistence_format` | No 0.4 solve there; another program's file; damaged; another model; the part that `item` names does not convert. |
| `size`; `replay` | `PS1:resource_limit.persistence_size`; `PS3:input.checkpoint_replay` | Over a limit of the format, whose 100,000,000 turns are those really replayed (its reference reader counts every path in full); the turns do not give the saved position. |
| `locked`, `unlocked` | `PS3:busy.legacy_session_locked` | 0.4 has it open; its `engine.lock` is missing. |
| `changed`, `unwatched` | `PS3:input.source_preservation_unverified` | The 0.4 folder changed meanwhile; the system has no watch (every system but Windows). |
| `again`; `place` | `KN5:input.confirmation_required`; `KN4:input.session_exists` | Imported already: ask, then send `"again": true`; the place is taken or not allowed. |
| `full`, `denied`, `held`, `disk` | `KN4:resource_limit.disk_full` | A file was not written, or a temporary one not removed: no room; no access; another program has it; anything else. The contract has one code for them. |
| `stopped`; `unknown` | `KN7:cancelled.by_user`; `PS3:unknown_outcome.import_publication` | The solver stopped it; the rename may have happened: look in `session`. |
| `unsynced`; `other` | null; `PS1:input.persistence_format` | The solve stands, its name may not outlast a power cut; a fault of the program. |

A start that is refused at once has the number 0, no receipt, and its reason in `m6h_last_error`: a wrong request, a place in a
solve or a 0.4 folder, a measured run, or `KN7:busy.lane_full` while another import runs.

## What the window package builds

The menu row and the choice of a file or folder; a page that shows the look, with `record` and `copy` told as "not in the new
solve"; the question for `again`; progress and a stop button; words for each `why`; "open it now": `session.resume` of `session`.

## Limits

- The new solve begins at the head, with no undo to before it, and so does a practice copy of it, which repeats the turns made
  since. Unless the head is solved, `jumble.on` is refused with `KN5:input.jumble_on_labels_only`, and `session.reset` is refused
  too and leaves its recovery copy, as every reset that fails. The list of solves gives an imported one `puzzle` null.
- 0.4's macros, settings, filters and keys are in the record only, and neither a backup nor a practice copy has that record, the
  origin or the copy of the 0.4 file: who wants them keeps the 0.4 folder, or the new solve's own.
- A program that is killed while it copies leaves a whole 0.4 solve in `c600-import-…` in the temporary folder. The next look or
  import removes it by its mark, which a running one keeps locked. The tool `c600-import` makes no mark: its folder stays, and
  so does `.name.….new` beside the place of a solve.
- Run on Linux with a watch of the tests. Left for Windows: the build, its watch, 0.4's lock, a full disk, a held temporary copy.
