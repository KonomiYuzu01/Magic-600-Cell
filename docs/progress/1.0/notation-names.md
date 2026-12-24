# How a cell, an orbit, a piece and a position are written

Written by the mathematician, 24 December 2026; corrected the same day after two independent reads, and decided by the
owner that day ([decision](../../wiki/decisions/owner-decisions-2026-12-24-notation-form.md)). It changes no canonical id.
The rest of the program's notation follows in [notation.md](notation.md), which uses these four forms unchanged.

Every example here was computed on the retained model, unless it says "not computed".

## 1. The four forms

| Concept | Display form | Short form | Typed form | Example and its canonical id |
| --- | --- | --- | --- | --- |
| Cell | `C14 (φ³, φ, 0, 1/φ)` | `C14` | `C14` | cell 14 of 1 to 600 (index 13 in the old 0-based count) |
| Orbit | `O30 (2, 16)` | `O30` | `O30` | orbit 30 of 0 to 34 |
| Piece | `O30.C3.bad` | `C3.bad` | `O30.C3.bad` or `C3.bad` | piece 1000 |
| Position | `@O30.C3.bad` | `@C3.bad` | `@O30.C3.bad` or `@C3.bad` | position 1000 |

**The difference between a piece and a position is the mark `@`, read "at".** A name without `@` is a piece: a solid
thing that travels. The same name with `@` is a place, which never moves. A piece is named after its Home, so piece
`C3.bad` is solved exactly when it sits at `@C3.bad` with every sticker right. **The name of a piece never changes**,
wherever the piece goes.

At a first look the inspector shows the plain id beside the name: `O30.C3.bad · piece 1000`.

## 2. What each part means

| Part | Meaning in one sentence |
| --- | --- |
| `C14` | Cell number 14, counted from 1 to 600; a grip has the number of its cell. |
| `(φ³, φ, 0, 1/φ)` | The exact direction of the cell's centre in the four axes W, X, Y, Z, with φ = (1 + √5)/2. |
| `O30` | Orbit number 30, always two digits, from `O00` to `O34`: the pieces that turns can carry into one another. |
| `(2, 16)` after an orbit | Each piece of this orbit has 2 stickers and, wherever it is, lies inside the caps of 16 grips. |
| `C3` in a piece or position | A cell on which the piece has a sticker when it is Home; if there are several, the one with the lowest number. |
| `bad` | The corners of cell C3 that this place is nearest to, nearest first; what is not written is farther away. |
| `@` | "The place called", as opposed to the piece that belongs there. |

The four corners of every cell are called `a`, `b`, `c`, `d` in the model's own fixed order. They are not the marks 1 to
4 of the Grip frame, which the solver can change (ADR-D01.75).

**How to read the corner letters.** Draw the cell as a tetrahedron. `@O30.C3.bad` is the place on cell C3 nearest to
corner b, then to corner a, then to corner d; corner c is the farthest. The letters also show what kind of place it is.

| Orbit's place in the cell | Letters | Examples of orbits |
| --- | --- | --- |
| At one corner, or towards it, equally far from the other three | 1 letter | O02, O15, O29, O33, O34 |
| Between two corners, equally near to both | 2 letters, in alphabetical order | O01, O06 |
| Nearest one corner, then a second, equally far from the other two | 2 letters, nearest first | O07, O10, O17, O21, O24, O28, O31 |
| In the middle of a face | 3 letters, in alphabetical order | O00 |
| Two of the three written corners are equally near | 3 letters, that pair in alphabetical order | O03, O08, O11, O22, O25, O32 |
| All four distances differ | 3 letters, nearest first | O04, O05, O09, O12 to O14, O16, O18 to O20, O23, O26, O27, O30 |
| The fixed centre of the cell | the digit 0 | piece `C14.0`, position `@C14.0`, no orbit number |

For a piece with 2 stickers the three letters are the corners of the triangle between its two cells. For a piece with 5
stickers the two letters are the ends of an edge. For a piece with 20 stickers the one letter is a vertex.

**One sticker and its slot.** A sticker and a slot add their cell after `:`, read "on". `C3.bad:C20` is the sticker of the
piece that belongs on C20, and `@C3.bad:C20` is the slot there. This ending is never left out, also when the piece has
only one sticker: `@O07.C194.bc` is a position, and `@O07.C194.bc:C194` is its slot. The centre works in the same way:
`C14.0:C14` is its sticker and `@C14.0:C14` its slot. In Full, no turn changes the centre's position or label. In Jumble, a
turn of its own cap turns it in place, so its exact pose can change.

**Mirror twins.** The two numbers name an orbit uniquely except in four pairs: O04 and O05, O12 and O13, O18 and O19,
O26 and O27. The members of a pair are mirror images, and the display form adds a sign inside the bracket:
`O05 (1, 5, +)` and `O04 (1, 5, −)`. The sign is `+` when the corner order is an even rearrangement of `abcd`, and `−`
when it is odd.

## 3. How the three forms relate

1. **Display** is the full form, for the inspector, a card or a first mention. **Short** is the display form with parts
   left out. **Typed** is what a person can type; it is plain ASCII, and the program reads it back to one object.
2. For a piece and a position, the display form and the full typed form are the same characters. Nothing is converted.
3. For a cell and an orbit, the brackets are a description. They are not needed to name the object and are not typed.
4. What may be left out, and when:

| Part | May be left out when |
| --- | --- |
| The bracket after a cell or an orbit | Always. |
| `O30.` | The working orbit is O30 and the screen shows it, as in the relationship strip. |
| `C3.` | Only inside a picture or a list that is about cell C3 alone; the form is then `.bad` or `@.bad`, and it is never copied or typed. |
| `@` | Never. |
| The letters | Never. `C3` alone is the cell. |
| `:C20` | Never. Without it the name is the whole piece or the whole position. |

5. A piece, a position or a slot is copied out of the program as an address: its kind, the edition of the naming, the
   model's id and the full name with its orbit. The form is in `notation.md`, section 4.3. A cell and an orbit are copied
   as they are typed, `C14` and `O30`.

## 4. Reading rules for typed names

- A place on several cells may be typed through any of them. `@O30.C20.cad` and `@O30.C3.bad` are the same position,
  1000. The program always answers with the lowest cell number.
- `C3.bad` without an orbit is read in the working orbit **at the moment when it is entered**. The program puts the orbit
  in front at once and keeps the id. A later change of the working orbit changes nothing. If there is no working orbit,
  the short name is refused. This matters, because 17 orbits can read `C3.bad`: it is piece 1000 in O30, piece 932 in O05
  and piece 1028 in O32.
- A field that needs a place refuses a piece name, and the other way round. It never converts silently.
- `O7` is read as `O07`. Capital and small letters are read alike. Spaces before and after a name are dropped; a space
  inside a name is refused. Two equally near letters may be typed in either order, and the program answers in alphabetical
  order.
- A cell number with a leading zero is refused, for example `C013`. In version 0.4, `home(C013)` meant index 13, which is
  cell C14, but `cell(C013)` meant cell C13. The program cannot know which one is meant.

The exact grammar, and 103 texts with their answers, are in `notation.md`, section 4.

## 5. One worked example

The piece `O30.C3.bad` (piece 1000) is solved. It has stickers on C3 and C20. Turn grip C3 once by its third-turn
(generator 6). The turn carries corner a to c, c to b, and b to a, and leaves d alone. So the place with the letters `bad`
goes to the place with the letters `acd`. The piece moves there and keeps its name:

| Question | Written | Canonical id |
| --- | --- | --- |
| Which piece? | `C3.bad` | piece 1000 |
| Where is it now? | `@C3.acd` | position 894 |
| Where does it belong? | `@C3.bad` | position 1000 |
| Which piece belongs where it now sits? | `C3.acd` | piece 894 |
| One line | `C3.bad @C3.acd` | piece 1000 at position 894 |

Replacing the letters is the whole rule here, because no two corners are equally near in O30. In other orbits the equally
near letters are put back into alphabetical order, and then the lowest cell of the new place is taken. `C2(ad)(bc)` sends
`@O00.C2.abd` to the letters `dca`, in order `acd`, and this place is written `@O00.C1.bcd`, because it lies on C1 too.
The full rule is in `notation.md`, section 3.3.

In the relationship strip, with Target `@C3.bad` and the Target frame Home, the Wanted piece is always `C3.bad`: the
Target without its `@`. The Occupant is whatever piece name stands there.

These are more pairs of names and ids, for a drawing that needs real data:

| Name of the piece | Its cells | Piece id, and id of its Home position | Sticker slots |
| --- | --- | --- | --- |
| `O00.C1.acd` | C1, C14 | 1 | 1, 5630 |
| `O07.C194.bc` | C194 | 60000 | 83715 |
| `O14.C15.bdc` | C15, C19 | 5000 | 6240, 7971 |
| `O20.C10.dcb` | C10, C12 | 3700 | 4296, 5033 |
| `O31.C328.ca` | C328 | 100000 | 141947 |
| `O33.C600.d` | C600 | 177119 | 259798 |
| `O34.C1.a` | 20 cells, C1 the lowest | 116 | 116 and 19 more |

## 6. Why this and not the 0.4 form

Version 0.4 wrote position 1000 as `⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T`. It was exact, but it had four faults:
it was about 40 characters long, its last part looked like a move to carry out, a keyboard has no keys for it, and a
piece and a position had the same text. The new form has at most 12 characters (8 without the orbit) plus the `@`, it
describes a place in the picture, and the `@` separates place from piece.

What was checked, on all 177,120 positions (the 600 centres included) and 259,800 sticker slots:

- Every position has its own name, and every name reads back to its position, through each of its cells.
- Inside one orbit the short names are all different.
- "Equally near" is exact and not a rounding: it was tested by the mirror that swaps the two corners, which carries the
  place's set of caps to itself.
- The cells that share a place agree on its corners. They agree on their order, too, except that corners which are equally
  near have no order among themselves; the alphabet orders them for writing only.
- Each cell's third-turn acts on its own corner letters as a → c → b → a, and its half-turn as a ↔ d, b ↔ c, in all 600
  cells.
- Every character of these forms is in IBM Plex Sans and IBM Plex Serif. The angle brackets `⟨ ⟩` and the raised minus
  sign of version 0.4 are not, so the forms avoid them: `1/φ` stands for φ − 1. Lilex, the face for notation, has no
  root sign, so φ√5 is written `φ+2`, the same number.

This shows that the names are complete and unique. It does not show that people read them well: that needs a glance test
with solvers at 11 px, against plain ids.
