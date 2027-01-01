# W8. Replay and pictures of a solve: the host's half, for the window

Picks S4.1 to S4.4 ([k2-picks.md](../k2-picks.md)): after a whole solve its replay in one minute and its picture stay, and a stretch goes out as three pictures. This file says what must never happen, what the window sends, and what it shows. Code: `renderer/bridge/host/src/pictures.rs`, `films.rs` and `past.rs`. No window file is changed here.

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

Three calls of the host (`renderer/bridge/host/src/pictures.rs`). No row of the command table stands for them, so no program can make a picture or write a file with them; the window calls them when the solver asks. Each answers the same object, read with `m6h_answer`.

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
