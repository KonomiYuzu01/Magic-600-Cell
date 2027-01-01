# W4. A practice copy takes the solver's things with it: what the window sends and shows

The host half is done (`renderer/bridge/host/src/lifecycle/things.rs`, `lifecycle/things/scripts.rs`, `overlay/practice.rs`; `rust/c600-command/src/layer/things.rs`). No C function is new and the C interface keeps its version. A window that changes nothing already gets a copy with everything in it. What it cannot do yet is let the solver leave something out, and say what stayed.

## What the window sends

`session.practice` takes one more argument, `things`. Each kind is `true` or `false`; a kind that is not named comes along, and so does everything when `things` is missing.

```json
{"row":"session.practice","args":{"session":"<folder>","open":false,"confirm":true,
 "things":{"macros":true,"filters":true,"keys":true,"layouts":true,"scripts":false}}}
```

| Switch | What it covers |
|---|---|
| `macros` | each macro as it is saved now, under its version number, with its note, tile and sockets; what it was before stays in the history of the solve |
| `filters` | saved sets, saved filters and the applied filter |
| `keys` | key bindings and the grip map |
| `layouts` | named layouts and the arrangement by hand |
| `scripts` | the scripts in the box with their class, the active versions and the values of their controls, the solver's own modules with the library of their saved versions, and the consents to texts of other authors |

- `things` beside `fixture`, an unknown kind and a value that is neither `true` nor `false` are refused with a sentence, and no copy is made.
- The appearance always comes along. A set that a layer of locks needs comes along even when `filters` is `false`, because the lock would hold something else without it.

## What the window gets

The answer of the taking over has `things` beside `made`, or beside the report of the copy that was opened:

```json
"things":{"came":[{"count":12,"kind":"macro"}],
 "stayed":[{"count":1,"kind":"script","names":["tools/away.6cs"],"reason":"unusable","why":"its file is not there"}]}
```

- `kind` is one of `macro`, `macro_note`, `macro_sockets`, `set`, `saved_filter`, `applied_filter`, `staged_filter`, `marked_place`, `grip_map`, `arrangement`, `key_binding`, `named_layout`, `theme`, `script`, `boxed_file`, `active_script`, `control_values`, `unsaved_script`, `untitled_script`, `module_in_use`, `own_module` (with the library of its saved versions), `consent` (one for each text of another author that the solver agreed to), `customisations`.
- `reason` is one of four, and `why` is the sentence to show:

| `reason` | Meaning |
|---|---|
| `left_out` | the solver switched its kind off |
| `of_the_solve` | no copy has it: marked places, a filter that was only typed, a log or a notebook in the box, a script's text that was not saved |
| `unusable` | it does not read, its file is gone, or nothing tells whose it is |
| `safe_mode` | safe mode reads no customisations, so the copy has the built-in ones |

- `count` may be 0 with a reason, for example when the list of the active versions is damaged and nobody knows how many there were. Show `why` then, without the number.
- `names` has the names of those that have one. Show what stayed even when the rest came: "12 macros, 3 scripts. Stayed: 1 script (its file is not there)."

## What changes for the window

1. **Taking over asks twice.** The first `m6h_lifecycle_take` of a copy is now always answered with the busy code ("the solve is getting its place"): the worker gives the copy its place, and opens it there when the window goes to it. Ask again at the next step, as `PracticeWindow.Step` and `SessionLifecycle.Step` already do. A stop after that moment leaves the copy on the disk, and the receipt says where.
2. **A copy has its own customisations.** While it is open, `m6h_overlay_state` answers `"practice": true`, and every change of a key, a layout or the appearance stays in the copy. At the change into the copy, and back, the next `m6h_overlay_state` has `applied`: lay it as after any commit. The customisation window should say "in this practice copy" while `practice` is true.
3. **A copy has its own script files**, in `files/` of its folder, under the names of the solve. Saving there never touches the solver's file. `m6h_documents` lists such a folder once one of its files is open.
4. **`scripts.json` is copied byte for byte** where the window keeps it for the solve. Restore it in the copy as in any solve, with `m6h_restore_program`: the host checks each version again before it is active.
5. **A macro that came from the solve's history** has the source kind `solve_history` in `macro.library`. `SolveMacros.cs` maps an unknown kind to "unknown source" today. It should read "from the history of the solve", with no link, since that entry is not in the copy.

## What stays as it was

- A copy of a fixture, and a copy that an earlier version made, have the customisations of the account.
- The backup of a practice copy has its records but not its customisations and script files, and says so. The copy that a reset makes first has neither.
- `jumble-contact-classes.json`, another file of the window in the solve's folder, is not copied: it was not in the order.

## How it was measured

`openings::frame` in `renderer/bridge/host/tests/openings/frame.rs`. A test counts the bytes that the window's thread reads at each part of a copy, for few and for many things, and looks at no clock. `measured` writes the times for 600 macros and 200 scripts.

Release build with debug assertions, each part three times on a machine that did nothing else:

| What the window's thread does | No things | 600 macros and 200 scripts |
|---|---|---|
| `session.practice` is asked for | 1.3 to 6.2 ms | 1.7 to 7.0 ms |
| First taking over: the worker is told to give the copy its place | 0.12 to 0.15 ms | 0.13 to 0.16 ms |
| Second taking over, `open` false: the copy stands beside the solve | 0.04 ms | 0.04 to 0.05 ms |
| Second taking over, `open` true: the window goes into the copy | 29 to 37 ms, 480,744 bytes read | 48 to 57 ms, at most 481,701 bytes read |
| For comparison, the worker in all | 0.23 to 0.33 s | 0.84 to 0.92 s |

Most of what the last way reads is the file of the twist menu, as at every opening. What grows there is no reading: the solve that is left is released on the window's thread, 5 to 13 ms of the difference, as at every change from one solve to another.

This is Linux, without the window. On Windows neither the times nor a copy in the real program have been tried yet.
