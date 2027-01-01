# W8. Replay and pictures of a solve: the host's half, for the window

Picks S4.1 to S4.4 ([k2-picks.md](../k2-picks.md)): after a whole solve its replay in one minute and its picture stay, and a stretch goes out as three pictures. This file says what must never happen, what the window sends, and what it shows. Code: `renderer/bridge/host/src/pictures.rs`, `films.rs` and `past.rs`. No window file is changed here.

## Must never happen

Each has its test, named in the last section.

**Pictures as files**

1. After a cancel, a failure, a lost display, or the end of the solve, a file of the job stays in the folder: a picture, the beginning of one, or a temporary file.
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
