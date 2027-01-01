# W8. Replay and pictures of a solve: the host's half, for the window

Picks S4.1 to S4.4 ([k2-picks.md](../k2-picks.md)): after a whole solve its replay in one minute and its picture stay, and a stretch goes out as three pictures. This file says what must never happen, what the window sends, and what it shows. Code: `renderer/bridge/host/src/solve_pictures.rs`, `films.rs` and `past.rs`. No window file is changed here.

## Must never happen

Each has its test, named in the last section.

**Pictures as files**

1. After a cancel, a failure, a lost display, or the end of the solve, a file of the job stays in the folder: a picture, the beginning of one, or a temporary file. (From the first name on a cancel comes too late, and all files come.)
2. A file that was there is written over, although the solver did not say yes to that very name; also when it came to be there after the question.
3. The frame thread waits for the replay, a picture's state, the graphics card, the packing or the disk.
4. A picture shows another state than that of the step which the answer gives for it, or the present state in place of an earlier one.
5. The file holds more than the picture: a path, a name, a time, the program.
6. A cancel is told although the files are written, or files are told although they are not all there.
7. A picture takes the pane of an earlier state its picture, or leaves a place on the graphics card taken.

**Replay**

1. The length or the step that the bar shows is a guess which is told as known.
2. A seek shows another step than it says.
3. The replay goes on after a stop, a close, the end of the solve, or a lost display.
4. The replay leaves out its last picture, or waits for ever for one.
5. On a slow machine no picture is ever shown, because each is out of date when it is ready.
6. The frame thread waits for the replay, or a seek in a long solve costs it a frame.

**A click in the picture of an earlier state**

1. The piece or its place is read from the present state, or from a step that the film went to after the click.
2. A click acts on the solve, its selection or its roles.
3. A click on an old picture that is no longer there is answered with a piece.

## Pictures as files: what the window sends and shows

Three calls of the host (`renderer/bridge/host/src/solve_pictures.rs`). No row of the command table stands for them, so no program can make a picture or write a file with them; the window calls them when the solver asks. Each answers the same object, read with `m6h_answer`.

| Call | What it does |
| --- | --- |
| `m6h_pictures_start(host, request, request_len, camera)` | begins a job; one runs at a time |
| `m6h_pictures_state(host)` | how the newest job stands; ask once a frame while it runs |
| `m6h_pictures_cancel(host)` | ends it, unless its files are being written |

`camera` is the 16 numbers of `m6h_set_camera`: send those of the view that the solver looks at, so that the file shows the puzzle as it is turned now. The request is

```json
{"solve": 0, "of": "solve", "file": "Pictures/first solve.png", "width": 1920, "height": 1440, "replace": []}
```

- `of` is `"solve"` for the three pictures of a finished solve, `{"stretch": 812}` for the three of the stretch that ended with the finishing step 812 (an `entry` of the record's `finished`), or `{"step": 97}` for one picture of the state after step 97. The state that the solve began from is the step with the solve's own number.
- The three pictures are the state that the solve or the stretch began from, the one after half of its steps, and its last one. They are the three files `...-1.png`, `...-2.png` and `...-3.png`. A stretch of one step has no second. Nowhere in the picks or in ADR-D03 is written which three; this was decided here.
- `file` is `<folder>/<name>.png`. The folder's name comes from `m6h_open_folder`, as for the record's own file (`ShellAdapters.Record.cs`, `Export`). Propose a neutral name as that one does; a solve's name goes into the file's name only when the solver typed it there.
- `width` and `height` are 1 to 4096. The picture is drawn for that shape, so nothing is stretched.

The answer is

```json
{"version": 1, "job": 3, "solve": 0, "status": "running", "step": "draws", "drawn": 1,
 "files": [{"file": "Pictures/first solve-1.png", "entry": 0, "written": false, "there": false}],
 "unconfirmed": null, "why": null}
```

| `status` | What the window does |
| --- | --- |
| `none` | no job was begun in this window |
| `running` | shows that it works, with `step` (`reads`, `draws`, `writes`), `drawn` and the cancel; at `writes` the cancel has no use any more |
| `asks` | nothing was written. Asks the solver about the files with `there`, as for the record ("... is there already."), and after a yes starts again with the names of exactly those in `replace` |
| `done` | says where the files are; shows `unconfirmed` where it is not null |
| `cancelled` | nothing was written; `why` has words when the solve was closed |
| `failed` | shows `why`. A file with `written` is there all the same: one that was replaced after a yes, or that could not be taken away again |

- The same question can come twice: a file may come to be there after the first answer. Ask again; the host never replaces a name that is not in `replace`.
- The job goes on while the solver turns, and shows none of those turns. It ends with the solve, unless it writes already.
- A refused start (a wrong size, a solve that is not finished, a job that runs) gives an error code with its words in `m6h_last_error`, and begins nothing.

## The replay and its bar: what the window sends and shows

The record pane is as before: `view.open` with `record/<solve>` or `record/<solve>/<from>-<to>`, `m6h_film_open`, `m6h_set_pane_record`. Three calls are new (`renderer/bridge/host/src/films.rs`), and like `m6h_film_at` and `m6h_film_state` each answers the film's state.

| Call | What it does |
| --- | --- |
| `m6h_film_seek(host, view, len, what, number)` | goes to the state after a step: with `what` 0 after the step with that number in the solve (0 is where the solve began), with `what` 1 after the action with that number in the journal (an `entry` of the record) |
| `m6h_film_play(host, view, len, millis)` | replays from where the bar is, or anew when it is at the end. `millis` is the time of the whole record, 1,000 to 3,600,000; 0 is one minute. From the middle it takes the rest of that time |
| `m6h_film_stop(host, view, len)` | stays where it is |

The state after such a call, in a solve of 20,000 steps:

```json
{"version": 1, "view": "history", "solve": 0, "status": "ready", "position": 901, "positions": 1800,
 "step": 10004, "steps": 20000, "entry": 10105, "asked": null, "playing": true, "millis": 60000,
 "drawn": {"position": 900, "entry": 10094, "digest": "..."}, "calculated": 1800, "whole_steps": true,
 "bytes": 73772936, "stopped_at": null, "why": null}
```

- `positions` is the length of the replay, at most 1,800, and `position` where it stands. `steps` is how many steps the solve has, and `step` the one that is shown. All of these are null until the record is read: show no number then, and no bar that looks like one.
- Draw the bar over `steps` and send a drag as `m6h_film_seek` with `what` 0. With Jumble off every step has its picture, also one that the replay passes over. Where Jumble was on, a long solve has pictures of some steps only: then `step` is the nearest earlier one that has a picture, and `asked` is the one that the solver wanted. Show both, or move the handle back to `step`.
- A seek to a step which is not read yet is kept. `step` stays as it is and `asked` has the wanted one, until the picture can be shown.
- `drawn` is what the newest confirmed frame shows, and it comes after `step`. Words about the picture belong to `drawn`.
- The replay moves on with each `m6h_pump` and `m6h_frame`. So while `playing` is true, go on drawing frames and ask the state once a frame. It needs no clock of the window.
- It goes on from a picture only after a frame had it, for at most five seconds. On a slow machine it therefore passes over pictures, and the last one is always shown before `playing` becomes false. When no pane shows the record, it goes by the clock alone.
- It ends with a stop, `view.close`, `m6h_film_close`, the end of the solve and a lost display. After a lost display the record is closed; open it again.
- Refusals, with their words in `m6h_last_error`: "The record is still being read." (`M6H_E_UNAVAILABLE`; try again when `steps` is a number), "That step is outside the record.", "A replay takes from one second to one hour." and "Name a step by its number or by its action." (`M6H_E_INVALID_ARGUMENT`). None of them changes what is shown.
- When a part of the record cannot be read, or a picture is not the state that the journal has there, `status` is `stopped`, with `why` and the step's action in `stopped_at`. That picture is never shown. The ones before it can still be looked at.

Since the record is now read by a thread of its own, `view.open` no longer says that a journal is damaged. The state says it after `m6h_film_open`, as `stopped`.

## A click in the picture of an earlier state: what the window sends and shows

`HostLibrary.Films.cs` has both calls already. Ask `m6h_pick_record_request(host, x, y, &ticket)` with a point of the record pane, then `m6h_pick_record_poll(host, ticket)` once a frame while `state` is `pending`.

```json
{"state": "ready", "hit": true, "view": "history", "position": 2, "entry": 2, "sticker": 40198, "piece": 871,
 "at": 40211, "place": 903, "stood": {}, "slot": 7, "digest": "..."}
```

(The numbers are an example, and `stood` is the whole entry of the piece in the form of `m6h_place`.)

- `position` and `entry` name the picture that was clicked. Say the step in the answer, because the film may have gone on since.
- `piece` is the piece that stood there then, and `place` where it stood; `at` is the slot of the clicked sticker. In a jumbled state `place` and `at` are null for a piece off the lattice.
- `stale` names nothing: the picture went away before the answer. `ready` with `hit` false is a click beside the puzzle. A frame without that picture takes no click ("That picture is no longer shown.").
- A click is never a selection in the present solve. Offer that as an action of its own if it is wanted.
- **Changed meaning:** before this package `sticker` held the number of the place under the point, and `position` the one that the film wanted at that moment. A caller written for the old form has to be read again. No window file calls it yet.

## Rows for the command table, proposed only

No row was added, because other packages edit `docs/progress/1.0/command-rows-round.json` at present. `file.solve.picture.export` beside the record's own export would let a key and the palette begin a picture. The bar needs no row.

## Measured

In a release build on a Linux machine with four cores, without a graphics card; the crafted solve has 20,000 steps of 24 turns.

| What | Time |
| --- | --- |
| The length is known, after the journal was read | 24 ms |
| Every step can be shown, after the journal was read | 3.4 s, with 74 MB |
| A seek with its answer, on the frame thread | 21 µs, at most 89 µs |
| The picture's state and its arrays for a seek, on the worker | 25 ms, at most 49 ms, over 200 seeks |
| Reading a journal with 5,050 actions, on the film's own thread | 60 ms |

Before, the same record was replayed by the command layer: 100 s at 4,000 steps until every picture could be shown. A solve that had Jumble on at any time still goes that way, and keeps 1,800 pictures at most.

A close in the moment in which the journal is read waits for the end of one reading, 9 ms at 5,050 actions.

Not measured: the upload to a real graphics card, which comes after the 25 ms, and how long `view.open` takes in a solve of 20,000 steps.

## The record of a unit

The evidence of a played unit names an earlier picture by its journal action and by that action's digest. A picture between the turns of one action has neither, and until this package the host gave it the digest of a state that the journal does not have; the judge then called the whole unit Unprovable. Now such a picture gets no `past` row. The form of the record has not changed.

## What was proved, and what Windows still has to show

Proved on Linux over the fake core, which answers as the real one does but draws nothing: every rule above, with the tests below.

Windows with a real card still has to show:

1. `K2PastWalksTheHostsOwnAnswers` with the new `tools/looklab/tests/host_past_answers.json`. The film's state has new fields, and the old ones kept their meaning.
2. A file's picture beside the same view in the window: colours, turn and edges; and a file of 4096 by 4096 pixels.
3. That the replay looks even at one minute, and what the upload of a picture costs the frames beside it.
4. A lost display during a job and during a replay, by the real driver.
5. A file name that Windows refuses, a folder without the right to write, and a full disk, with the words that the window shows.

## Where each rule is tested

`pictures` is `renderer/bridge/host/tests/pictures/mod.rs`, `replay` is `tests/replay/mod.rs`, `past` is `tests/past.rs`, and `films` is `src/films/tests.rs`.

| Rule | Tests |
| --- | --- |
| Files 1 | `pictures`: `a_cancel_leaves_no_file_or_comes_too_late_and_says_so`, `a_file_that_fails_takes_the_others_with_it`, `a_lost_display_ends_the_picture_and_the_next_one_works`, `the_end_of_the_solve_ends_the_picture_before_its_first_file` |
| Files 2 | `pictures`: `a_file_that_is_there_is_replaced_only_after_a_yes_to_its_name` |
| Files 3 | `pictures`: `a_cancel_leaves_no_file_or_comes_too_late_and_says_so` (the job's thread stands still at each of its steps, and frames go on) |
| Files 4 | `pictures`: `a_finished_solve_gives_its_beginning_its_middle_and_its_end`, `a_step_shows_its_own_state_and_never_the_present_one`, `a_step_with_jumble_on_shows_that_state` |
| Files 5 | `pictures`: `a_file_holds_the_picture_and_nothing_else` |
| Files 6 | `pictures`: `a_cancel_leaves_no_file_or_comes_too_late_and_says_so`, `a_file_that_fails_takes_the_others_with_it` |
| Files 7 | `pictures`: `a_picture_takes_nothing_from_an_open_record`, `a_picture_waits_for_room_on_the_card_and_then_says_so` |
| Replay 1 | `films`: `each_step_of_a_long_solve_is_shown_as_it_was`, `a_replay_waits_for_the_record_and_ends_with_it`; `replay`: `a_record_that_is_still_read_has_no_length` |
| Replay 2 | `films`: `each_step_of_a_long_solve_is_shown_as_it_was`, `a_stretch_keeps_the_numbers_of_its_solve`, `a_step_without_a_picture_is_told_beside_the_one_that_is_shown`, `a_state_that_the_journal_does_not_have_is_not_shown`, `a_picture_made_from_the_last_one_is_the_same`, `a_journal_is_read_up_to_its_moment_or_not_at_all`; `replay`: `a_seek_shows_the_step_that_it_says`; `rust/c600-command/tests/replay_film.rs`: `a_record_with_jumble_off_has_every_state_of_its_solve` |
| Replay 3 | `replay`: `nothing_goes_on_after_the_end_of_a_replay`; `films`: `a_replay_begins_where_the_bar_is` |
| Replay 4 | `films`: `a_replay_takes_its_time_and_ends_on_its_last_picture`, `a_replay_does_not_wait_for_ever`; `replay`: `a_replay_is_seen_from_its_first_picture_to_its_last`, `a_replay_without_a_pane_goes_by_the_clock` |
| Replay 5 | `films`: `a_slow_machine_shows_pictures_and_the_last_one`; `replay`: `a_replay_waits_for_its_picture_and_no_frame_waits` |
| Replay 6 | `replay`: `a_replay_waits_for_its_picture_and_no_frame_waits`, `a_record_that_is_still_read_has_no_length`; the measurement is `films`: `a_seek_in_20000_steps` |
| Click 1 | `past`: `a_click_on_an_earlier_state_names_the_piece_that_stood_there_then`, `a_click_keeps_its_step_when_the_film_goes_on`, `a_click_on_an_earlier_jumbled_state_says_whether_the_piece_stood_on_the_lattice` |
| Click 2 | `past`: `never_3_click_in_record_pane_never_acts_on_live_solve` |
| Click 3 | `past`: `a_click_on_a_picture_that_is_gone_names_nothing` |
| The record of a unit | `src/past.rs`: `only_the_state_after_a_whole_action_has_a_name_in_the_record` |
