# P13, version A: the push, its numbers and the half that is built

Belongs to `P13.md`. The Rust half is built: the text `renderer/bridge/host/src/readings/fourth.6cs`, the reading `view.fourth` in `readings/fourth.rs` beside it, and their tests. The core is unchanged. The numbers below are counted by `P13-push.py`, which stands beside this page and reads nothing but the files in `assets/`; it draws each cell as one tetrahedron and measures no time. They say what covers what, not how it looks.

## Outwards alone uncovers nothing

The cells nearer to the eye lie around the others in the ordinary picture. Pushed straight outwards, they still lie around them: behind and before, left and right. So a pushed cell goes outwards **and back along the line of sight**. It stays whole, it stays in the frame, and what it covered is free.

`open` is the part of the area of the staying cells, as if they were drawn alone, where one of them is now seen. Four depths (0.75, 0.35, 0, -0.5) and five turns, 20 pictures for each row; the edge is 1 at the border of a square pane.

| outwards | back | open, mean | open, least | pushed cells seen, mean | least | edge of the picture |
|---|---|---|---|---|---|---|
| 0 | 0 | 0.04 | 0.00 | 0.27 | 0.09 | 0.58 |
| 1 | 0 | 0.03 | 0.00 | 0.27 | 0.09 | 1.15 |
| 2 | 0 | 0.03 | 0.00 | 0.21 | 0.04 | 1.73 |
| 1 | 4 | 0.77 | 0.60 | 0.48 | 0.26 | 0.58 |
| 2 | 3 | 0.65 | 0.38 | 0.47 | 0.24 | 0.99 |
| 2 | 4 | 0.72 | 0.47 | 0.50 | 0.26 | 0.86 |
| 2 | 5 | 0.76 | 0.52 | 0.51 | 0.28 | 0.78 |
| 2 | 6 | 0.78 | 0.57 | 0.51 | 0.29 | 0.70 |
| 2 | 9 | 0.80 | 0.66 | 0.51 | 0.29 | 0.55 |
| 3 | 6 | 0.75 | 0.51 | 0.53 | 0.29 | 0.94 |
| 3 | 9 | 0.80 | 0.57 | 0.54 | 0.30 | 0.74 |

What a viewer gains, for outwards 2 and back 5:

| depth | cells that stay | seen in the ordinary picture | seen now | seen if they were drawn alone |
|---|---|---|---|---|
| 0.75 | 555 to 560 | 20 to 36 | 62 to 82 | 81 to 98 |
| 0.35 | 410 to 440 | 0 to 10 | 86 to 111 | 104 to 117 |
| 0.0 | 300 | 0 | 87 to 100 | 101 to 120 |
| -0.5 | 113 to 130 | 0 | 61 to 65 | 57 to 73 |

**Chosen: outwards 2, back 5.** More on the way back opens a little more and makes the pushed cells smaller. Both amounts are named once, in the text (`let outwards`, `let back`), so that `back` can be set by eye on Windows: change that one number, and the tests read it from there. From 4 to 9 all corners stay in the frame.

## The count by hand

Cells and pieces whose middles stand in front of a depth, straight from the assets. The test of the reading holds the program to these numbers, with Jumble off, after turns, and with Jumble on while every piece is on the lattice; off the lattice it is held to a slow count over all slots with the exact poses.

| eye | depth | cells | pieces | partly |
|---|---|---|---|---|
| (0.0, 0.0, 0.0, 1.0) | 0.75 | 40 | 9971 | 3782 |
| (0.0, 0.0, 0.0, 1.0) | 0.25 | 190 | 52343 | 7562 |
| (0.0, 0.0, 0.0, 1.0) | -0.125 | 330 | 94895 | 5042 |
| (0.0, 0.0, 0.0, 1.0) | -0.6875 | 530 | 154547 | 3782 |
| (0.5, -0.1, 0.7, 0.5) | 0.75 | 42 | 11039 | 2774 |
| (0.5, -0.1, 0.7, 0.5) | 0.25 | 203 | 56855 | 6176 |
| (0.5, -0.1, 0.7, 0.5) | -0.125 | 346 | 98921 | 6428 |
| (0.5, -0.1, 0.7, 0.5) | -0.6875 | 540 | 157679 | 3404 |

## What the window's half needs to know

- The reading goes through `m6h_solve_read`; the head of `readings/fourth.rs` has the whole form. `eye` is the **last row of the 4D turn that the pane draws with**.
- When the slider rests: ask with `stop`, take `text` and give it to the own view (`m6h_own_stage_check`). Until the view says `shown` with the same `source`, the old picture stands with the numbers of its own depth.
- While the view turns: ask with the `depth` of the text that is drawn. The answer repeats the request, so a number never belongs to another turn.
- Stop 0 has no text. The window takes the stage out (`m6h_own_stage_clear`, 1), and the ordinary picture is the core's own.
- `cells` is null while a piece stands off the lattice; the line then names the pieces alone.
- `named` counts the pieces that the last turn moved or that a conflict names: how many of them are pushed, and how many partly. Nothing is held back from the push.
- Two stops can have the same depth where the cells leave no gap between them. The text is then the same too.
- The text is not in `examples/stages/`, where `P13.md` had put it: it ships in the host, which writes the depth into it. The list of the examples and the language inventory stay as they are.

## What only Windows can show

Whether one sees what lies behind; how the bend at the depth looks; whether 5 is the right way back; the time from the slider's rest to the new picture; the frame rate with the picture open; whether the built-in colours, the marks and a pick stay right while only the vertex stage is replaced, and whether a marked piece is covered by nearer ones.
