# The program's notation

Written by the mathematician, 24 December 2026; corrected the same day after two independent reads.
It changes no canonical id and no model file.

**What is settled.** The owner decided the written form of names and turns and all twelve conflicts in section 7 on
24 December 2026 ([nine](../../wiki/decisions/owner-decisions-2026-12-24-notation-conflicts.md),
[the rest](../../wiki/decisions/owner-decisions-2026-12-24-notation-form.md)). The names themselves are explained in
[notation-names.md](notation-names.md). Package N1 of the [wiring plan](k2-wiring-1-plan.md) builds from these two files.

Every example was computed on the retained model or read from a recorded sample, unless it is marked *(not computed)*.

## 1. Six rules that hold everywhere

1. **The record is literal.** A word is stored as the exact list of moves that ran. The notation here only shows it. Two
   words that end in the same state stay two words, and the program never replaces one by the other.
2. **Products run left to right.** `M N` means: do M, then do N. This is the only order in the program, for turns, words
   and effects.
3. **`@` marks a place.** A name without `@` is a thing that travels (a piece or a sticker). A name with `@` is where it
   can be (a position or a slot).
4. **`′` undoes.** `M′` is M backwards: its moves in reverse order, each one reversed.
5. **A bracket directly after a cell is a turn.** `C3(acb)` turns grip C3 and carries corner a to c, c to b, and b to a.
6. **A number is a fact.** A residual or a count never says what to do about it, and no symbol marks one as good or bad.

One check of rule 2: `C3(acb) C3(ad)(bc)` equals `C3(abd)`. In the other order it equals `C3(adc)`.

**Move and turn.** A *move* is one executed letter of the record: one signed generator, or one item of the twist menu
when Jumble is on. A *turn* is what one sees: one rotation of one grip. The shortest record of an ordinary turn has 1, 2
or 3 moves. A record may be longer, and then it is shown with its own length: 6, 6, 6, 6 is `C3(acb) · 4 moves`.

"Equals" in this file is said about Full: two words end in the same state from every state. It never means that they are
the same record. With Jumble on, two words are equal only if they are also allowed in exactly the same states (LB1.9).
Three times menu item 2 is therefore not equal to the empty word: at a blocked cap its first letter is refused, while the
empty word is allowed.

## 2. How to read the tables

- **Today** gives the screen or file and the form it has now. Sources are shortened: `Solving.cs` and other `.cs` files
  are in `tools/looklab/app/Chrome/Model/` unless a folder is given; `core.py` is the 0.4 engine; D01, D02 and D03 are
  the design records; `rev4` is `ADR-D01-rev4-solving-surface.md`; `terms` is `docs/progress/1.0/glossary/terms.json`.
- **Typed in 1.0** gives what a person can type. "No" means that no input place of 1.0 takes it. "Later" means that a
  form exists in section 4.6 but 1.0 does not read it.
- **Source** is *maths* (standard mathematics), *custom* (twisty-puzzle custom) or *new*.
- **Word?** answers whether a word is better than the symbol on the screen.

## 3. The tables

### 3.1 Cells, vertices and poles

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Cell | `cell 3`, counted from 0 (`SampleCheck.cs:34,47`); `C1` to `C600` in 0.4 | `C14 (φ³, φ, 0, 1/φ)` | `C14` | `C14` | One of the 600 tetrahedral cells, numbered from 1. | `C14` | 0.4, kept | Symbol |
| Pole of a cell | `⟨φ³,φ,0,φ⁻¹⟩` in 0.4 | `(φ³, φ, 0, 1/φ)` | left out | No | The exact vector from the centre of the 600-cell to the centre of the cell, in the axes W, X, Y, Z. | C13 is `(φ+2, φ, φ, φ)` | maths | Symbol, in the inspector only |
| Corner of a cell | none | `C3 corner a` | `a` beside the cell | No | One of the cell's four vertices in the model's fixed order a, b, c, d. | corners a, b, c, d of C3 are V6, V7, V8, V4 | new | Symbol with the word "corner" |
| Vertex | `V1` to `V120` (`docs/STRUCTURE_EXPLORER.md`) | `V6` | `V6` | Later | One of the 120 vertices, in the order of the positions of O34. | V6 is `@O34.C3.a` | 0.4, kept | Symbol |
| Opposite cell | none | `opposite C593` | none | No | The cell whose pole is the negative of this one. | the opposite of C3 is C593 | maths | **Word.** `−C3` would read as a backward turn |
| Distance between cells | "Shells" (`rev4:70`) | `C20 is 1 step from C3` | `1 step` | No | The smallest number of shared faces to cross from one cell to the other; at most 15. | C3 and C20 | maths | **Word** |

### 3.2 Orbits, positions, pieces, slots, colours

A sticker or a slot always names its cell after `:`, also when the piece has only one sticker. Without that ending the
name is the piece or the position.

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Orbit | `O30` (`Solving.cs:31`); `2S·16C·1` in 0.4 | `O30 (2, 16)` | `O30` | `O30` | A largest set of positions that ordinary turns can carry into one another. The bracket gives stickers and caps for each piece. | O30 has 7,200 pieces | 0.4 id; bracket new | Symbol |
| Mirror twins | `·α`, `·β` in 0.4 | `O05 (1, 5, +)` | `O05` | `O05` | Two orbits with the same two numbers whose corner orders have opposite parity. | `O04 (1, 5, −)` | maths | Symbol |
| Piece | `pc0014` (`Solving.cs:33`) | `O30.C3.bad` | `C3.bad` | either form | A solid labelled object, named after its Home. The name never changes, wherever the piece goes. | piece 1000 | new | Symbol; the plain id beside it in the inspector |
| Position | `p0014` (`Solving.cs:32`) | `@O30.C3.bad` | `@C3.bad` | either form | A place that one piece can fill, fixed in space. | position 1000 | new | Symbol; the plain id beside it in the inspector |
| Piece at a position | `pc0014 · at p0020` | `C3.bad @C3.acd` | the same | No | The named piece is now at the named position. | after `C3(acb)` from solved | new | Symbol |
| Sticker | `sticker N` (`Inspect.cs:70`) | `O30.C3.bad:C20` | `C3.bad:C20` | No | The sticker of the piece that belongs on cell C20. Read `:` as "on". | sticker label 8577 | new | Symbol; in a sentence "the sticker for C20" |
| Sticker slot | `sticker N` (`Inspect.cs:70`) | `@O30.C3.bad:C20` | `@C3.bad:C20` | in Find only | The place on cell C20 where one sticker of this position lies. | slot 8577; `@O07.C194.bc:C194` is slot 83715 | new | Symbol |
| Fixed centre of a cell | none | piece `C14.0`, position `@C14.0`, sticker `C14.0:C14`, slot `@C14.0:C14` | the same | as for the others | The piece in the middle of a cell. It has no orbit. In Full, no turn changes its position or its label. In Jumble, a turn of its own cap turns it in place, so its exact pose can change. | piece and position 4670, slot 5629 | new | Word "centre" where there is room |
| Home cell of a sticker | `color(C1)` (`core.py:402`) | `home cell C20` | `C20` | in a filter: `home_cell(C20)` | The cell on which the sticker belongs. | the home cells of `O30.C3.bad` are C3 and C20 | new word | Word "home cell", then the cell |
| Colour, colour class | legends, such as the contact classes (D02.21) | its name in words | none | No | A set of cells that are painted alike in a view. It never identifies a cell (owner, 2 October 2026). | none | owner | **Word.** A symbol would look like an identity |

### 3.3 Grips and turns

**Where a turn sends a place.** This holds for a place on the gripped cell itself:

1. Write the place from the gripped cell and replace each letter as the turn says.
2. Put letters that are equally near into alphabetical order.
3. If the place lies on several cells, write it from the one with the lowest number.

| Turn | From | After step 1 | After step 2 | After step 3 |
| --- | --- | --- | --- | --- |
| `C3(acb)` | `@O30.C3.bad` | letters acd | the same: no ties in O30 | `@O30.C3.acd` |
| `C1(ad)(bc)` | `@O00.C1.acd` | letters dba | abd | `@O00.C1.abd` |
| `C2(ad)(bc)` | `@O00.C2.abd` | letters dca | acd | `@O00.C1.bcd`, because C1 is lower |

The rule is about places. The piece that travels keeps its own name. A cap also holds places that are not on the gripped
cell; the letters do not say where those go, and the program looks it up: `C3(acb)` sends `@O30.C1.dbc` to `@O30.C9.dba`.

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Grip | `grip: cap 2, frame 5` (`KeyMap.cs:148`) | `grip C3` | `C3` | `C3` | The cell about whose pole a turn is made. | C3 | custom | Word, then the cell |
| Cap | `cap 150`, from 0 (D02.12, `CapMap.cs:25`) | `cap C151` | `C151` | `C151` | The region that a grip turns. | cap 150 in the kernel is cap C151 | 0.4 word, one number | Word, then the cell |
| Third-turn | `twist(cell 2, axis 0, +1)`; `T2` | `C3(acb)` | `(acb)` when the grip is shown | Later | A turn by 120° that keeps one corner; the letters say where the other three go. | generator 6 | maths (cycles) | Symbol |
| Half-turn | `H2` | `C3(ad)(bc)` | `(ad)(bc)` | Later | A turn by 180° that swaps the corners in two pairs. | generator 5; −5 is the same rotation | maths | Symbol |
| The 11 turns of a grip | twist radial, `(123)` in frame marks (`GripFrame.cs:129`) | the 8 forms `(xyz)` and the 3 forms `(xy)(zw)` | the same | Later | The even rearrangements of a, b, c, d, except the one that moves nothing. | see the next table | maths | Symbol |
| Several moves seen as one turn | separate moves | `C3(bcd) · 3 moves` | the same | Later | Neighbouring moves of one grip, shown as the one rotation that they make. Opened, the row lists each move with its signed number. Moves that cancel stay visible as `C3 no turn · 2 moves`. | 5, 6, 5 and −6, 5, −6 both show as `C3(bcd)` | new | Symbol with the count |
| Frame marks on keys | `(123)`, "Third-turn (123)" (`GripFrame.cs:153`) | `(123)` | the same | No | The turn read on the marks 1 to 4 that the solver has set. It is never stored. | *(not computed)* | D01.75 | Symbol, on keycaps only |
| Inverse | `-6`; `twist(…, -1)`; `S⁻¹` (`terms:3269`) | `C3(abc)` for a turn, `M′` for a word | the same | Later | The turn or word that undoes the first one. | `C3(acb)′` equals `C3(abc)` | custom | Symbol |
| Power | `twist(…, +2)` | `M²`, `M³`, then `M^12` | the same | Later | M done that many times. | `C3(acb)²` equals `C3(abc)` | maths | Symbol |
| No turn at a grip | `z` with item 0 (`RepairList.cs:14`) | `no turn at C92` | `no turn` | No | A recorded letter that names a grip and turns it by nothing. | menu item 0 at cap C92 | — | **Word** |
| Empty word | none | `no moves` | `e` in a formula | No | The word with no letters. It is always allowed. | in Full, `C3(acb)³` equals `e` | maths | **Word**, except inside a formula |
| Angle | "turn by 72°" | `120°` | the same | No | The angle of a turn about its pole. Never negative; the letters give the direction. | an ordinary turn has 120° or 180° | maths | Symbol |
| Jumble turn | `cap 91 twist 21` (`JumbleViews.cs:199`), `I_a[k]` | `C92(0ca) 120°` | `C92(0ca)` | Later | A turn that moves `0`, the cell itself, onto another of five tetrahedra. | menu item 50 | new | Symbol; the item number beside it in the inspector |
| Seat | keys and glyphs (D02.42) | the seat glyph | none | No | The letter that a jumble turn carries onto 0. Seats 1, 2, 3, 4 are c, d, b, a. | `(0ac)` is in seat 1 | D02.42 | Glyph |

| Moves in the shortest record | Turns |
| --- | --- |
| 1 | `(ad)(bc)`, `(acb)`, `(abc)` |
| 2 | `(adc)`, `(adb)`, `(abd)`, `(acd)` |
| 3 | `(bcd)`, `(bdc)`, `(ac)(bd)`, `(ab)(cd)` |

**Why the record must stay literal.** `C3(bcd)` leaves slot 877 where it was. But the first move of 5, 6, 5 carries it to
slot 1000, and the first move of −6, 5, −6 to slot 1004. If its place `@O02.C3.a` is protected, both words pass Net and
both fail Strict at move 1. The display alone hides this, so the count of moves always stands beside such a turn.

**The jumble letters.** The 60 items of the menu carry the cell's tetrahedron onto five tetrahedra with the same centre.
`0` is the cell's own. The letter `x` (a, b, c or d) is the one that stays in place under the two third-turns that keep
corner x. A turn is then an even rearrangement of 0, a, b, c, d. This is the pinned menu I_a, in its pinned order:

| Where `0` comes from | 72° | 144° | 120° | 180° |
| --- | --- | --- | --- | --- |
| kept: 0 stays | none | none | 2 `(acb)`, 3 `(adc)`, 4 `(abd)`, 5 `(abc)`, 6 `(bdc)`, 7 `(bcd)`, 8 `(adb)`, 9 `(acd)` | 1 `(ad)(bc)`, 10 `(ab)(cd)`, 11 `(ac)(bd)` |
| seat 1: `c` goes to `0` | 12 `(0abdc)`, 26 `(0dabc)`, 28 `(0bdac)` | 16 `(0adbc)`, 24 `(0dbac)`, 27 `(0badc)` | 20 `(0ac)`, 29 `(0dc)`, 31 `(0bc)` | 25 `(0c)(bd)`, 30 `(0c)(ab)`, 32 `(0c)(ad)` |
| seat 2: `d` goes to `0` | 15 `(0acbd)`, 56 `(0bacd)`, 58 `(0cbad)` | 18 `(0abcd)`, 33 `(0bcad)`, 54 `(0cabd)` | 22 `(0ad)`, 52 `(0bd)`, 59 `(0cd)` | 53 `(0d)(ab)`, 55 `(0d)(bc)`, 57 `(0d)(ac)` |
| seat 3: `b` goes to `0` | 17 `(0adcb)`, 34 `(0dcab)`, 40 `(0cadb)` | 13 `(0acdb)`, 35 `(0cdab)`, 39 `(0dacb)` | 19 `(0ab)`, 36 `(0db)`, 42 `(0cb)` | 37 `(0b)(ac)`, 38 `(0b)(cd)`, 41 `(0b)(ad)` |
| seat 4: `a` goes to `0` | 44 `(0dbca)`, 45 `(0cdba)`, 48 `(0bcda)` | 47 `(0bdca)`, 49 `(0dcba)`, 51 `(0cbda)` | 43 `(0ba)`, 46 `(0da)`, 50 `(0ca)` | 14 `(0a)(cd)`, 21 `(0a)(bd)`, 23 `(0a)(bc)` |

Item 0 is no turn. The table holds at each of the 600 caps, in that cap's own letters. It belongs to the menu with
identity `fddc8532b918…` and order digest `5a0429d2946f…`; the full values are in `rust/c600-jumble/src/nu.rs:98-101`. The
menu's identity does not depend on the order of its items (KN1.3), but the item numbers do: in the reversed order, item 50
would be `(acd)` instead of `(0ca)`. So a stored word keeps its item numbers together with both digests, and under another
order it is refused or converted, never read as it stands.

A cycle of five does not show its angle: `C1(0abdc)` is 72° and `C1(0acdb)` is 144°. So the display form of a jumble turn
always gives the angle.

### 3.4 Words, products, commutators, conjugates

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Word | `word[+1, +12]` in 6cs-1; one statement for each move (`Session.cs`) | `C1(ad)(bc) C6(acb)` | the first turns, then `… 94 moves` | as 6cs-1 source only | A list of moves, done from left to right. The record holds the literal letters. | generators 1, 12 | custom | Symbol |
| Length | `94 moves` | `94 moves`; `106 turns · 110 moves` | `94` | No | The exact number of recorded letters. The number of turns may stand before it. | the seed of O30 has 94 moves; the star of 3.5 has 110 | today's word | **Word** |
| Length with Jumble on | "exact expanded length with its alphabet" (D02.31) | `3 twists, menu I_a` | `3 twists` | No | The number of menu letters, with the name of the menu. | the repair of cap C151 in 3.12 | D02.31 | **Word** |
| Product | `compose(M, N)` or `concat` in 6cs-1 | `M N` | the same | Later | M, then N. | `C3(acb) C3(ad)(bc)` equals `C3(abd)` | custom | Symbol |
| Group | none | `(M N)²` | the same | Later | The brackets make several turns into one word. | `(C1(acb) C6(acb))′` equals `C6(abc) C1(abc)` | maths | Symbol |
| Commutator | `[H0, T5]` (`terms:3278`); "Three-cycle A" | `[M, N]` | the same | Later | The word `M N M′ N′`. | `[C1(ad)(bc), C6(acb)]` in 6cs-1 is 1, 12, −1, −12; the seed atlas records 1, 12, 1, −12, and each stays as it is | custom and maths | Symbol, with the word "commutator" at its first use |
| Conjugate | `S⁻¹ M S` (`terms:3269`); `conjugate(setup, recipe)` (`Editor.cs:32`) | `P M P′` | the same | Later | P brings pieces to where M acts, M acts, and P′ takes them back. The glossary's S is P′. | with P = `C3(abc)` it moves as many stickers as M, 2,885 | custom | **Words** for the parts: Prepare, Core, Cleanup |
| Prepare, Core, Cleanup | the same words (`rev4:18,65`) | the words | the words | No | The three parts of an operation in the order in which they run. A Cleanup is often the Prepare backwards, but it need not be. | none | owner | **Word** |
| Star | `star_step`; "star" | `star O30, node 703` | `star 703` when O30 is shown | No | A shipped word, named by its orbit, its frame node and its direction. | 110 moves; effect in 3.5 | 0.4, kept | **Word** and number |
| Star backwards | sign −1 | `star O30, node 703, backwards` | `star 703 backwards` | No | The inverse of that word. | effect `(A X B)` | 0.4, kept | **Word** |

A star is never named by its three places. In O00 the nodes 0 and 113 have the same A, B and X, but their words have 2,218
and 2,228 moves, and they send slot 257637 to two different slots, 7911 and 9960.

The form `[S: M]` of some twisty-puzzle sites is not used. There it means S M S′, and here the glossary uses the
letter S for the other end of the word. A reader could not tell which is meant.

### 3.5 Effects

These forms describe what a word does to sticker slots. They exist only while the state is on the lattice, and one effect
names either only positions or only slots.

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Effect | "Operation" in Cycles (`rev4:28`) | a list of cycles | `3 pieces in O30` | No | What a word does to all sticker slots, as a permutation from source to destination. | `C3(acb)` changes 4,596 slots | maths | Words for the total, cycles for the detail |
| Cycle of places | an arrow diagram (Cycles) | `(@C3.cba @C573.bca @C5.bca)` | `(A B X)` | No | What is at the first place goes to the second, and so on; the last goes to the first. It does not say how a piece turns, nor which word did it. | star O30, node 703 | maths | Symbol |
| Cycle of slots | none | `(@C3.bad:C3 @C3.acd:C3 …)` | none | No | The same for slots. It is needed when a piece turns in its place. | under `C3(acb)`, slot `@C3.bad:C20` goes to `@C3.acd:C8` | maths | Symbol, in the inspector only |
| Cycle type | none | `349 three-cycles, 67 four-cycles, 291 swaps, 5 five-cycles` | `349 × 3, 67 × 4, 291 × 2, 5 × 5` | No | How many cycles of each length the effect has on positions. | `[C1(ad)(bc), C6(acb)]` | maths | **Word.** Small raised counts cannot be read at 11 px |
| Support | `support` (`terms`) | `changes 1,924 places` | `1,924 places` | No | The places whose stickers differ after the whole word. | the same commutator; in 2 places the piece only turns | maths | **Word** |
| Effect signature | 35 slots with glyphs (`rev4:22`); D02.29 | the glyph row | the glyph row | No | The orbits that the effect changes, one slot for each orbit. | the star above changes O30 only | D01.70 | Glyph; numbers in the tooltip |
| Effect of a word that leaves the lattice | `numeral.undefined` in the 35 slots (D02.29) | the undefined sign, with the exact length and the menu | the same | No | There is no permutation of slots, so no cycles, no support and no signature. | *(not computed)* | D02.29 | The frozen sign |

### 3.6 Orientation and frames

These forms, too, are for a piece that sits exactly at a position. A piece off the lattice has a pose (3.12).

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Orientation as a fact | none | `C3.bad:C20 @C3.acd:C8` | `C20 on C8` | No | The sticker that belongs on C20 is now on C8. This needs no chosen frame. | after `C3(acb)`: C3 on C3, C20 on C8 | new | Symbol in lists, words in sentences |
| How many facts are needed | none | none | none | No | None for a trivial group, one for a piece with 2 stickers or with 5 stickers that only rotate, two for the groups of order 10 and 60 (for a piece with 20 stickers, two that are not opposite). | O17, a piece turned at Home: C1 on C6, C6 on C11, C11 on C14, C14 on C9, C9 on C1 | maths | — |
| Orientation group | glyphs named trivial, C2, C5, D5, A5 (`rev4:29`, `terms:734`) | `5 orientations` and the glyph | the glyph | No | The rearrangements of its stickers that a piece can show at one place: 1, 2, 5, 10 or 60. | O00 2, O17 5, O06 10, O34 60, O30 1 | maths | **Word and glyph.** The names C2 and C5 are also cells |
| Frame | "frame" | `frame` | none | No | An ordered choice of a piece's reference stickers. | none | 0.4 | **Word** |
| Unknown frame | `Unknown frames` (`Solving.cs:258`) | `unknown` | `unknown` | No | The program has not read the orientation. It is not zero and not wrong. | none | D03.28 | **Word**, never `?` or 0 |
| Target frame | `Home`, or `Captured` with `r 1205` (`Solving.cs:227`) | `Home`; `Captured at r1205` | `Home`; `r1205` | No | The state with which the Target is compared. A captured frame stores the full revision reference (3.11), not the short sign. | *(not computed)* | D01.62 | **Word** |

Until the generators of the orientation groups are fixed together with the frames, 1.0 writes orientations only as facts.

### 3.7 The relationship strip

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Target | `Target p0014` (`Solving.cs:219`) | `Target @C5.bca` | `X`, in a cycle only | a position | The position that the solver wants to fill next. | position 1771 | D01.62 | **Word** |
| Occupant | `pc0014` (`Solving.cs:221`) | `Occupant C5.bca` | `in it C5.bca` | No | The piece that is now in the named position. | in the solved state | D01.62 | **Word** |
| Wanted | `pc0014`, `at p0020` (`Solving.cs:188,223`) | `Wanted C5.bca @C3.acd` | `C5.bca in A` | a piece | The piece that belongs in the Target under the Target frame. | *(not computed)* | D01.62 | **Word** |
| Buffer A, Buffer B | `Buffer A p0003` (`Solving.cs:225`) | `Buffer A @C3.cba` | `A` | No | The two fixed positions through which the pieces of an orbit pass. | O30: A is `@C3.cba`, B is `@C573.bca` | D01.62 | **Word**; `A` and `B` only in a cycle |
| Next | `pc0031 O12` (`Solving.cs:230`) | `Next O12.C9.dba` | `C9.dba` in the working orbit | a piece | The solver's bookmark for a later piece. | *(not computed)* | D01.62 | **Word** |

### 3.8 Residuals and counts

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Residual | `O30 · 12 of 7200 not exact` (D03.28, `Solving.cs:242`) | `O30 · 12 of 7,200 not exact` | `12 not exact` beside the orbit | No | The pieces of the orbit that are not at Home in the right orientation, or whose frame is unknown. The second wording of D03.28, "not at Home, not exact", stays for the case that it is written for. | *(12 is an example)* | D03.28 | **Word.** Only the comma is new |
| Residual classes | five lines of words (`Solving.cs:257`) | the same words | the numerals in the same order | No | Positions not at Home, wrong buffer occupants, orientation errors, unknown frames, exactly solved. | none | D01.64 | **Word** |
| No number to show | `numeral.undefined`, pending, incomplete, unknown | four different signs, as frozen | the same | No | *Undefined*: the number has no meaning now, as a residual off the lattice (D02.6). *Pending*: not computed yet. *Incomplete*: the count was cut off. *Unknown*: not read. None of them is 0. | none | D02.6, D02.22, D03.28 | The frozen signs and words |
| Orbit solved | a mark (`rev4:16`) | the mark | the mark | No | Every sticker of the orbit is in its own slot. | none | D01.64 | Glyph with a label |
| Large number | `7200` | `7,200` | `7,200` | `7200` | A count with a comma after every three digits. It always has a unit. | 259,800 slots | English custom | — |
| Change | `ΔN` (D02.32) | `ΔN −434` | the same | No | The value after minus the value before. | from the recorded sample | maths | Symbol, in that table only |

### 3.9 Protection and checks

Every verdict says at which level it was made. In Full the check compares sticker labels. In the Jumble puzzle it compares
exact poses (KN1.11). A label verdict never stands for a pose verdict.

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Orbit protected | `whole orbit` (`Solving.cs:75`) | `O30 protected` | the full lock | an orbit | Nothing in the orbit may change, at the level of the puzzle. | none | D01.65 | **Word and lock** |
| Position protected | `positions` (`Solving.cs:79`) | `@C3.bad protected` | the partial lock | a position | What is at this place may not change. | position 1000 | D01.65 | **Word and lock** |
| Piece protected | `identities` (`Solving.cs:80`) | `C3.bad protected` | the partial lock | a piece | The named piece may neither move nor turn, wherever it is. In Jumble this means its exact pose, also for a centre: a turn of C14 leaves the label of `C14.0` as it was and still breaks its protection. | piece 1000 | D01.65 | **Word**; "piece" on the screen, `identity` in the record |
| Set protected | sets | `set "Shell 1" protected` | the partial lock | No: chosen from the list | The same for each member of the set. | *(not computed)* | D01.65 | **Word** |
| Block protected | `a block` (`Solving.cs:81`) | `block "Shell 1" protected`, then its policy in words | the partial lock | No: chosen from the list | What the block's own policy preserves must stay as it is in the block's reference. This can be the places of its members or only the relations between them. | *(not computed)* | D01.65, `terms:480` | **Word** |
| Net check | `Net` (`rev4:17`) | `Net passed`, `Net failed`, `Net unchecked` | the chip | No | The whole word leaves all protected things as they were. | 6, 1, −6, shown as `C3(acb) C1(ad)(bc) C3(abc)`, passes for piece `O30.C3.bad` | D01.65 | **Word** |
| Strict check | `Strict` (`rev4:17`) | `Strict failed at move 1` | the chip | No | After every recorded move, all protected things are as they were. | the same word fails at move 1 | D01.65 | **Word** |

### 3.10 Sets, blocks and filters

Every part of a filter chooses a set of **places**, so that `&`, `|` and `!` always join things of the same kind. The
meanings here are for a state on the lattice.

| Concept | Today | Display | Typed in 1.0 | It chooses | Example | Source |
| --- | --- | --- | --- | --- | --- | --- |
| And, or, not | `& \| !` and `and or not` (`core.py:363-379`) | `&`, `\|`, `!` | the same, or the words | In both; in at least one; not in. `!` binds first, then `&`, then `\|`. | `O30 & cap_of(C3) & !cell(C3)` has 168 places | program custom |
| On a cell | `cell(C3)` (`core.py:402`) | `cell(C3)` | the same | The places that have a slot on cell C3. | `O30 & cell(C3)` has 24 places | 0.4, same meaning |
| In a cap | `cap(C2)`, counted from 0 (`core.py:394-401`) | `cap_of(C3)` | the same | The places inside the cap of C3. The centre of C3 is one of them. | 3,097 places; `O30 & cap_of(C3)` has 192 | new spelling |
| In a layer | `layer(C3,L1)` (`core.py:402-417`) | `layer(C3, L1)` | the same | The places that have a slot on some cell exactly 1 step from C3. A place on several cells can be in two layers. | `@O30.C3.bad` is in L0 and in L1 of C3 | 0.4, same meaning |
| Next to a cell | `adjacent(C3)` | `adjacent(C3)` | the same | The places with a slot on a neighbour of C3. | none | 0.4, same meaning |
| Home on a cell | `color(C3)`; `home(C002)`, counted from 0 | `home_cell(C3)` | the same | The places that now hold a piece whose Home is on C3. | in the solved state the same as `cell(C3)` | new spelling |
| Home in a layer | `home_layer(C3,L1)` | `home_layer(C3, L1)` | the same | The same, for the Home of the piece now there. | none | 0.4, same meaning |
| One piece | `piece(P1000)` | `O30.C3.bad` | the name | The place where this piece is now. | after `C3(acb)` it is `@O30.C3.acd` | new |
| One place | `position(P1000)` | `@O30.C3.bad` | the name | This place, whatever is in it. | position 1000 | new |
| Rightly filled | `solved` (`core.py:429`) | `solved` | the same | The places that hold their own piece, rightly turned. The verdict that a whole orbit is solved is another thing (3.8). | after `C3(acb)`, 7,008 of the 7,200 places of O30 | 0.4, same meaning |
| Position and orientation | `position_correct`, `position_wrong`, `orientation_wrong` | the same words | the same | In this order: its own piece is there, turned in any way; another piece is there; its own piece is there, wrongly turned. | none | 0.4, same meaning |
| Sticker on a wrong cell | `color_wrong` (`core.py:267,433`) | `cell_wrong` | the same | The places where some sticker lies on a cell that is not its home cell. The palette and the view play no part. | after `C3(acb)`, `@O30.C3.acd` is one of them | 0.4 meaning, new word |
| By number | `stickers = 2`, `rank = 15` | the same | the same | `stickers` counts the stickers of the place. `rank` is the number of caps around it, less one; only the 600 centres have rank 0. | O30 has 2 stickers and rank 15 | 0.4, same meaning |
| By the work at hand | `active`, `selected`, `buffer`, `protected`, `preview` | the same words | the same | The working orbit; the place of the selected piece; the two buffers of the working orbit; the protected orbits; the places that the open preview touches. | none | 0.4, same meaning |
| A set by name | `set(name)` | the glyph (`rev4:21`) and the name | `set("name")` | The members of a Query set, a Piece set or a Position set. A query is read again in each state; the other two are fixed lists. | none | 0.4; the quotes are new |
| Nothing | `none` | `none` | `none` | No place. | `cell(C3) & cell(C593)` | 0.4 |

A block is not a filter. It has members, a reference and a policy, and it is shown by an outline and its name.

### 3.11 The two histories, states and digests

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Entry of the move history | `t-0214` (`Session.cs:367`) | `t214 "Three-cycle A"` | `t214` | `history:t-0214` as the argument of a command, as today; it is not 6cs-1 source | One committed step: a hand turn, a macro or a script run. | *(not computed)* | today's id without filler | Symbol with a name |
| Place inside an entry | `head t-0214, 3 of its 20 moves undone` (`PanelStates.cs:141`) | `t214, after move 17 of 20` | `t214.17` | Later | The state after the first 17 recorded moves. `.0` is the state before the first. | *(not computed)* | new | Words where there is room |
| Branch | `branch after t-0210 · 3 entries` (`Ui/SessionPanels.cs:782`) | the same words | `branch after t210` | No | A line of entries that was left and is kept. | *(not computed)* | D01.16 | **Word** |
| Layout history | a list of names | `layout step 31` | `step 31` | No | One change of the workspace. It never changes the puzzle. | *(not computed)* | D01.14 | **Word**; a letter would mix it with `t` |
| Revision | `revision 1205`, `r 1205`, `rev r` (`SessionCells.cs:225`, `Solving.cs:227`, D02.32) | `revision 1205` | `r1205` | No | The counter of puzzle states in the open session. The workspace and the protection have their own counters, and they are named in words. | *(not computed)* | today's forms joined | Word first, then `r1205` |
| Full revision reference | `RevisionRef` (KN1, `01-kernel.md:39-49`) | in details only | none | No | Session, epoch, model identity, mode, head, the three counters and the digest with its level. Captured frames, exchange and every recheck use this. | none | kernel | Neither; people do not read it |
| Preview | `Preview #7` (`Ui/SessionPanels.cs:440`) | `Preview 7` | `Preview 7` | No | A computed operation that is not committed. | *(not computed)* | — | **Word** |
| Digest | the first 12 hex digits (`Research.cs:716`) | `labels 88cc6e660964` | the first 12 digits with the level | No | A value computed from exact bytes. The level says what was read: labels or poses. The 12 digits are only for the eye; the program always compares the full value with its level. | solved; after `C3(acb)` it is `labels 7ea5f05a56c8` (0.4's function) | custom | Word for the level, then digits |

### 3.12 The Jumble puzzle

All values of this table are from the recorded sample `wj-ia-300`. `N_c` keeps its frozen form.

| Concept | Today | Display | Short | Typed in 1.0 | Definition | Example | Source | Word? |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pose of a piece | `off lattice` (`Inspect.cs:71`) | `on the lattice`; `off the lattice, height 4` | `height 4` | No | The exact rotation of the piece. Off the lattice it has no position, so no `@`. | *(not computed)* | glossary | **Word** |
| Total misalignment | `N` (D02.22) | `N 1,234 seams` | `N` | No | The number of misaligned cut cells, on all cuts. It may be pending or incomplete. | *(1,234 is an example)* | glossary | Symbol with the unit |
| Residuals while N is above 0 | `numeral.undefined` (D02.6) | the undefined sign for the whole strip and rail | the same | No | There are no positions to count. The switch is the exact lattice flag, never a pending N. | none | D02.6 | The frozen sign |
| Misalignment of a cap | `N_c 957 seams` (D02.22) | `N_c 957 seams` under the heading `cap C92`; `N(C92) = 957` in a list | `957` | `N_c ≥ 10`, `N_c <= 4`, `N_c = F_c` in the threshold field, as today | In plus Out minus twice Both. | 530 + 611 − 2 · 92 = 957 | glossary; the bracket is new | Symbol, with the cap named |
| In, Out, Both | `In`, `Out`, `A` (`JumbleReadouts.cs:94`, D02.22) | `In 530 · Out 611 · Both 92` | the numerals in this order | No | Cut cells covered from inside, from outside, and by one alignment domain on both sides. | cap C92 | glossary | **Word.** `A` is already Buffer A |
| Floor | `floor`, `F_c` (D02.14, D02.15) | `floor 81` | `81` in its slot | only as `N_c = F_c` | The size of In minus Out. Turns of this cap alone cannot bring N_c below it. | cap C92: 611 − 530 = 81 | glossary | **Word** |
| State of a cap | `blocked`, `closed`, `at floor`, `above floor` (D02.14) | the same words | the pattern | No | Blocked: a piece lies across the cut. Closed: N_c is 0. A blocked cap shows no N_c. | cap C151 is at floor, 44 | D02.14 | **Word and pattern** |
| Turn at a blocked cap | refused | `C92 is blocked` | the pattern | No | No turn of this grip runs, also not a turn followed by its reverse, and also not "no turn at C92". Only the empty word is still allowed (LB1.9). | *(not computed)* | kernel | **Word** |
| Cap covers | "Cap covers" (D02.38) | `C92 covers C151` | the same | No | The glossary's rule of ten aligned cut cells. It is a hint about the past, and it can fail. | *(not computed)* | glossary | **Word.** An arrow would look like an order to act |
| Repair with three turns | columns `x d`, `y z`, `ΔN` (D02.32) | `C151(ad)(bc) C92(0ca) C151(ad)(bc) · ΔN −434` | the three cycles | No | A turn of the named cap, one of a meeting cap, one of the named cap again. The record stays `x, d, y, z`. | record `x 1, d 91, y 50, z 1` | owner's exception of 17 October | Symbol. The rows stay in their fixed order without a rank |
| Repair with two turns | the same row with z 0 (D02.34) | `C92(0a)(cd) C228(0c)(bd) no third turn · ΔN −904` | two cycles | No | The z of the record is item 0. It is data and never a step, so the bar says "Repair 1 of 2" and "2 of 2". | record `x 14, d 227, y 25, z 0` | D02.34 | Symbol, and words for the missing turn |
| Copied repair | "Whole repair only" (D02.32, D02.33) | the frozen words | the same | No | Copying a row makes one sealed preview with its own record. It is committed or removed whole. Turns that the solver makes by hand are an ordinary word, also if they are the same turns. | none | D02.33 | **Word** |
| ν coordinates | `ν = 0` (D02.31); the band (D02.28) | `ν = 0` in the bar; the band's marks, dials and fixed dots | `ν = 0` | No | 45 numbers that ordinary turns never change. Off the lattice they are undefined, not 0. | *(not computed)* | glossary | Symbol, always with a term card |
| Off-lattice counts | `n2`, `n4`, `n6`, "above 6" (D02.22) | `height 2: 41 pieces` | `n2 41` | No | The number of pieces at each height; above 6 also the largest height. | *(41 is an example)* | glossary | **Word** |

## 4. What a person can type in 1.0

The commands of 1.0 take a cell, an orbit, a piece or a position, and the dispositions U4-022 and U4-079 ask for a filter.
A turn is made with the grip and the keys, and a program is written in 6cs-1. So 1.0 needs only the few forms below; the
rest waits (4.6). There is no reader for this filter in the Rust code yet.

### 4.1 One start rule for each input place

| Input place | It takes | It refuses |
| --- | --- | --- |
| Cell, grip or cap | `cell` | everything else, also a bare number, because `150` used to mean C151 |
| Orbit | `orbit` | everything else |
| Piece | `piece`, or an address of the kind Piece | a position, a slot |
| Position | `position`, or an address of the kind Position | a piece, a slot |
| Find | `cell`, `orbit`, `piece`, `position`, `slot`, or any address | a turn: the answer is a thing to look at, never an action |
| Filter | `filter` | an address, a slot, a cell alone |
| Threshold | the formulas of D02.15, unchanged (`CapThreshold.cs:29-41`) | — |
| Program editor and console | 6cs-1 source, unchanged | the notation of this file |

### 4.2 The grammar

```
cell      = "C" number ;                        (* 1 to 600 *)
orbit     = "O" digit [ digit ] ;               (* 0 to 34; O7 is read as O07 *)
piece     = [ orbit "." ] cell "." letters | cell ".0" ;
position  = "@" piece ;
slot      = position ":" cell ;
letters   = letter [ letter [ letter ] ] ;
letter    = "a" | "b" | "c" | "d" ;
number    = nonzero { digit } ;                 (* so C013 is refused *)
digit     = "0" | nonzero ;
nonzero   = "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" ;

address   = "Magic600." kind "|corner-letters-v1|" model "|" ( piece | position | slot ) ;
kind      = "Piece" | "Position" | "Slot" ;
model     = the 64 hexadecimal digits of the model id ;

filter    = both { ( "|" | "or" ) both } ;
both      = test { ( "&" | "and" ) test } ;
test      = ( "!" | "not" ) test | "(" filter ")" | atom ;
atom      = orbit | piece | position | state
          | ( "cell" | "home_cell" | "cap_of" | "adjacent" ) "(" cell ")"
          | ( "layer" | "home_layer" ) "(" cell "," level ")"
          | "set" "(" quoted ")"
          | ( "rank" | "stickers" ) ( "=" | "!=" | "<" | ">" | "<=" | ">=" ) count ;
level     = "L" count ;                         (* L0 to L15 *)
count     = "0" | number ;
state     = "all" | "none" | "active" | "solved" | "unsolved" | "position_correct" | "position_wrong"
          | "orientation_wrong" | "cell_wrong" | "selected" | "buffer" | "protected" | "preview" ;
quoted    = '"' qchar { qchar } '"' ;           (* at least one character *)
qchar     = '\"' | '\\' | plain ;                (* a backslash, then a quote or a backslash *)
plain     = any character except the quote, the backslash and a line end ;
```

Rules for the characters:

- **Tokens.** A name (`O30`, `C3`, `@O30.C3.bad`), a filter word, a level (`L1`), a count, a quoted text and each sign
  (`( ) , & | !` and the comparisons) is one token. No space may stand inside a
  token, except in quotes: `L 1` and `1 0` are refused.
- **Spaces.** Spaces and tabs before and after the whole text are dropped. Names and addresses are one token, so they have
  no space inside. In a filter, spaces, tabs and line ends may stand between any two tokens. They must stand between two
  tokens that are names, words, levels or counts: `2or` is refused.
- **Case.** Capital and small letters are read alike in names and filter words. The text in quotes and an address are read
  exactly.
- **Characters.** Outside quotes only plain keyboard characters are read. A letter that merely looks like a C is refused.
- **Trailing text.** Anything left over after the form makes the whole text wrong.
- **Limits of 0.4 that stay.** A filter has at most 2,048 characters and 40 levels.

### 4.3 What the program checks after the grammar

- The number of letters fits the orbit, no letter stands twice, the orbit has a place with this order, and the cell after
  `:` is one of the cells of the place.
- **A short name is bound when it is entered.** `C3.bad` is piece 1000 in O30, piece 932 in O05 and piece 1028 in O32; 17
  orbits can read it. So the program puts the working orbit in front at once, shows `O30.C3.bad`, and stores the id. A
  later change of the working orbit changes nothing. Without a working orbit the short name is refused.
- **An address is checked as a whole** before anything is used: kind, edition, model and the full name exactly as the
  program writes it. Example: `Magic600.Piece|corner-letters-v1|58c8…53f9|O30.C3.bad` (the model id is shortened here). A
  copied piece, position or slot travels in this form; the plain name goes beside it for people. A cell and an orbit have
  no address: they are copied as `C14` and `O30`, which their input places read. A copied sticker is text for people only.
- An address of 0.4 (`incidence-address-v1`) has its own reader. The two editions are never guessed from the name.

### 4.4 Old filter texts

A text that both 0.4 and 1.0 accept chooses the same places in both. Where a word changed its count or its meaning, it has
a new spelling, and the old spelling is refused with a hint. Move numbers (±1 to ±1200) never change.

An imported filter is read by the rules of 0.4, and then each part is written in the new words. Brackets and order stay.

| 0.4 | 1.0 | Why |
| --- | --- | --- |
| `cap(C3)`, `cap(3)` | `cap_of(C4)` | counted from 0 |
| `shell(C3, 1)`, up to depth 15 | `layer(C4, L1)` | counted from 0 |
| `shell(C3, 16)`, up to depth 30 | `none` | no cell is more than 15 steps away |
| `home(C013)`, `home_has(C013)` | `home_cell(C14)` | counted from 0 |
| `current(C013)`, `current_has(C013)` | `cell(C14)` | counted from 0 |
| `color(C3)`, `color_wrong` | `home_cell(C3)`, `cell_wrong` | the same choice; colour is only a class now |
| `cell(C013)` | `cell(C13)` | counted from 1; the leading zero goes, here and in `adjacent`, `layer`, `home_layer` |
| `orbit = O30`, `orbit != O30` | `O30`, `!O30` | the orbits are written out |
| `orbit < O02` | `(rank = 0 \| O00 \| O01)` | 0.4 gives the 600 centres the orbit −1; they are the places with rank 0 |
| `orbit >= O02` | `!(rank = 0 \| O00 \| O01)` | the shorter of the two lists is written |
| an orbit above O34, a piece or place above the last | `none` | it chooses nothing in 0.4 |
| `piece(P1000)`, `position(P1000)` | `O30.C3.bad`, `@O30.C3.bad` | names instead of ids |
| `everything`, `nothing`, `preview_support` | `all`, `none`, `preview` | one spelling is enough |
| `set(name)` | `set("name")` | names may have spaces |

`cap_of` has the pattern of `home_layer`, and no filter that 0.4 accepts can contain it with its bracket.

**When a translation is not possible.** Every part has an equal new form, but the new text can be too long (2,048
characters) or too deep (40 levels). Then the program does not translate: it says so, keeps the old text as it is, and does
not use it. In a list of rules the first rule that fits decides, so the whole list waits when one of its rules cannot be
translated.

### 4.5 Texts that were tried

These answers come from a small reader that follows 4.2 and 4.3. The working orbit is O30, the state is solved, and
`‹model›` stands for the full model id. Set names were not looked up.

**Accepted (41):**

| Input place | Typed | Read as |
| --- | --- | --- |
| Cell | `C14` | cell `C14` |
| Cell | `c600` | cell `C600` |
| Cell | ` C3 ` with a space at each end | cell `C3` |
| Orbit | `O30` | orbit `O30` |
| Orbit | `O7` | orbit `O07` |
| Orbit | `o07` | orbit `O07` |
| Piece | `O30.C3.bad` | piece 1000, `O30.C3.bad` |
| Piece | `C3.bad` | piece 1000, `O30.C3.bad` |
| Piece | `o30.c3.BAD` | piece 1000, `O30.C3.bad` |
| Piece | `O30.C20.cad` | piece 1000, `O30.C3.bad` |
| Piece | `O00.C2.dba` | piece 437, `O00.C2.abd` |
| Piece | `C14.0` | piece 4670, `C14.0` |
| Piece | `Magic600.Piece\|corner-letters-v1\|‹model›\|O30.C3.bad` | piece 1000, `O30.C3.bad` |
| Position | `@O30.C3.bad` | position 1000, `@O30.C3.bad` |
| Position | `@C3.acd` | position 894, `@O30.C3.acd` |
| Position | `@C20.cad` | position 1000, `@O30.C3.bad` |
| Position | `@O34.C3.a` | position 909, `@O34.C3.a` |
| Position | `@C14.0` | position 4670, `@C14.0` |
| Position | `Magic600.Position\|corner-letters-v1\|‹model›\|@O30.C3.bad` | position 1000, `@O30.C3.bad` |
| Find | `C3` | cell `C3` |
| Find | `O30` | orbit `O30` |
| Find | `C3.bad` | piece 1000, `O30.C3.bad` |
| Find | `@C3.bad` | position 1000, `@O30.C3.bad` |
| Find | `@C3.bad:C20` | slot 8577, `@O30.C3.bad:C20` |
| Find | `@O07.C194.bc:C194` | slot 83715, `@O07.C194.bc:C194` |
| Find | `@C14.0:C14` | slot 5629, `@C14.0:C14` |
| Find | `Magic600.Slot\|corner-letters-v1\|‹model›\|@O30.C3.bad:C20` | slot 8577, `@O30.C3.bad:C20` |
| Filter | `O30 & cell(C3)` | `O30 & cell(C3)`, 24 places |
| Filter | `O30&cell(C3)` | `O30 & cell(C3)`, 24 places |
| Filter | `O30 & cap_of(C3) & !cell(C3)` | `O30 & cap_of(C3) & !cell(C3)`, 168 places |
| Filter | `layer( C3 , L1 ) & o30` | `layer(C3, L1) & O30`, 96 places |
| Filter | `cell(C3) or not (O30 \| O34)` | `cell(C3) \| !(O30 \| O34)`, 169,828 places |
| Filter | `C3.bad \| @C3.acd` | `O30.C3.bad \| @O30.C3.acd`, 2 places |
| Filter | `CELL(c3) AND solved` | `cell(C3) & solved`, 433 places |
| Filter | `home_cell(C3) & set("Case A \| b")` | `home_cell(C3) & set("Case A \| b")` |
| Filter | `stickers >= 5 & cell(C3)` | `stickers >= 5 & cell(C3)`, 34 places |
| Filter | `rank = 0` | `rank = 0`, 600 places |
| Filter | `(rank = 0 \| O00 \| O01)` | `(rank = 0 \| O00 \| O01)`, 5,400 places |
| Filter | `!cell_wrong & O30` | `!cell_wrong & O30`, 7,200 places |
| Filter | `cell (C3)\|layer(C3, L15)` with a tab before L15 | `cell(C3) \| layer(C3, L15)`, 866 places |
| Filter | `set("a \"b\" \\ c")` | `set("a \"b\" \\ c")` |

**Refused (62):**

| Input place | Typed | Refused, because |
| --- | --- | --- |
| Cell | `3` | write a cell as C1 to C600 |
| Cell | `C013` | a cell number has no leading zero |
| Cell | `C0` | a cell number is 1 to 600 |
| Cell | `C601` | a cell number is 1 to 600 |
| Cell | `C 3` | write a cell as C1 to C600 |
| Cell | `cap C3` | write a cell as C1 to C600 |
| Cell | `C3.bad` | write a cell as C1 to C600 |
| Cell | `С3` (a Cyrillic С) | only plain keyboard characters |
| Orbit | `O35` | write an orbit as O00 to O34 |
| Orbit | `O007` | write an orbit as O00 to O34 |
| Orbit | `30` | write an orbit as O00 to O34 |
| Piece | `@C3.bad` | this place takes a piece, and this is a position |
| Piece | `C3` | a cell alone is not a piece or a place |
| Piece | `C3 .bad` | no name has this form |
| Piece | `C3.ba` | a name in O30 has 3 letters |
| Piece | `C3.aaa` | a corner is written twice |
| Piece | `C3.abe` | no name has this form |
| Piece | `O04.C3.bad` | O04 has no place with this corner order (its mirror twin has) |
| Piece | `O30.C14.0` | a centre has no orbit |
| Piece | `C3.bad:C20` | a sticker is not typed in 1.0; with @ in front it is a slot |
| Piece | `C3.bad C3.acd` | no name has this form |
| Piece | `p1000` | no name has this form |
| Piece | `Magic600.Position\|corner-letters-v1\|‹model›\|@O30.C3.bad` | this place takes a piece, and this is a position |
| Piece | `Magic600.Piece\|corner-letters-v2\|‹model›\|O30.C3.bad` | another naming edition: corner-letters-v2 |
| Piece | `Magic600.Piece\|corner-letters-v1\|‹other model›\|O30.C3.bad` | another model |
| Piece | `Magic600.Piece\|corner-letters-v1\|‹model›\|O30.C20.cad` | an address holds the full name exactly as the program writes it |
| Piece | `Magic600.Piece\|corner-letters-v1\|‹model›\|C3.bad` | no orbit is set, so write it, as in O30.C3.bad |
| Piece | `Magic600.Piece\|corner-letters-v1\|‹model›\|O30.C3.bad x` | no name has this form |
| Position | `C3.bad` | this place takes a position, and this is a piece |
| Position | `@ C3.bad` | no name has this form |
| Position | `@@C3.bad` | no name has this form |
| Position | `@C3.bad:C20` | this place takes a position, and this is a slot |
| Position | `@C3.bad:` | no name has this form |
| Position | `A` | no name has this form |
| Find | `@C3.bad:C4` | this place is not on cell C4 |
| Find | `C3(acb)` | no name has this form |
| Find | `[5, 6]` | no name has this form |
| Filter | `cap(C3)` | old word that counts from 0: old cap(C3) is cap_of(C4) |
| Filter | `home(C013)` | old word that counts from 0: old home(C013) is home_cell(C14) |
| Filter | `shell(C3, 1)` | old word that counts from 0: old shell(C3, d) is layer(C4, Ld) |
| Filter | `color(C3)` | write home_cell(…); colour is only a class |
| Filter | `C3` | a cell alone chooses nothing; write cell(…) or home_cell(…) |
| Filter | `layer(C3, 1)` | write a layer as L0 to L15 |
| Filter | `cell(C013)` | a cell number has no leading zero |
| Filter | `cell C3` | expected ( and found C3 |
| Filter | `O30 cell(C3)` | unexpected cell |
| Filter | `O30 & (cell(C3)` | the filter stops too early |
| Filter | `O30 & cell(C3) &` | the filter stops too early |
| Filter | `set(Case A)` | write the name of a set in quotes |
| Filter | `set("")` | the filter cannot read "") |
| Filter | `layer(C3, L 1)` | write a layer as L0 to L15 |
| Filter | `layer(C3, L16)` | a layer number is 0 to 15 |
| Filter | `layer(C3, L01)` | a layer number has no leading zero |
| Filter | `rank = 1 0` | unexpected 0 |
| Filter | `stickers = 02` | the number has no leading zero |
| Filter | `stickers = 2or O30` | the filter cannot read 2or O30 |
| Filter | `O30 and and O31` | unknown word and |
| Filter | `O30or O31` | unknown word O30or |
| Filter | `orbit < O02` | write the orbits themselves, as in O00 \| O01 |
| Filter | `color_wrong` | write cell_wrong; colour is only a class |
| Filter | `@C3.bad:C20` | a filter chooses whole places, not slots |
| Filter | `Magic600.Piece\|corner-letters-v1\|‹model›\|O30.C3.bad` | the filter cannot read -letters |

### 4.6 Later: forms that 1.0 does not read

They are shown or described above, and nobody needs to type them in 1.0. Each can be added without a change to 4.2.

| Form | What must be fixed before it is read |
| --- | --- |
| A typed turn, `C3(acb)`; a typed jumble turn, `C92(0ca)` | Which literal moves it records. A cycle has 3 or 5 different marks, or there are two swaps with 4 different marks; nothing else is a turn. This gives exactly 11 ordinary and 48 jumble turns, and a turn that moves nothing has no spelling. |
| A typed word with `′`, `'`, `²`, `^2`, groups, `[M, N]` | At most one ending for each factor, and a limit for the length. |
| A star or a cycle of places as input | A star needs its orbit, node and direction. |
| `C3.bad @C3.acd` as a question about the state | Its place in the filter. |
| `t214.17`, `r1205`, `V6` | An input place that needs them. |
| Orientation elements ρ and σ | Generators that are fixed together with the frames. |

## 5. Characters

IBM Plex Sans, IBM Plex Serif and Lilex all have the characters of the display forms, with one exception: Lilex lacks the
`≥` and `≤` of D02.15. The owner has decided that formulas are set in Plex Sans and that no maths face is added.

The three faces do not have these characters, so no form uses them: the raised minus and plus, `⟨ ⟩`, `∩ ∪ ∖ ∈ ∅ ⊆`,
`↦ ∘ ℤ`, and the small letter c below the line. Lilex also lacks `√` and `→` and most small lowered or raised digits.

The table of backslash names in `Editor.cs:50-54` gives characters for text in the editor. Nothing here needs a new one.
Its names `\inv` ⁻¹, `\mapsto` ↦, `\circ` ∘ and `\in` ∈ give characters that the three faces lack today.

## 6. Collisions found, and the way out

| Sign | Its meanings today | Way out |
| --- | --- | --- |
| Cell and cap numbers | Cells count from 1 (`C14`). Caps in the kernel, four old filter words and the look-lab's cells count from 0. | One number everywhere on the screen: the cell's. The kernel index shows only in raw data. |
| Move numbers | +1 to +1200 and their negatives. | They stay as they are, in the record and in source. |
| `cap(C3)` in a filter | It means index 3, so cell C4, while `cell(C3)` means cell C3 (`core.py:394-417`). | The new word `cap_of(C3)`; the old one is refused with its translation. |
| `(A B X)` | A star, and what it does to three places. | Only the effect. A star has its orbit, node and direction. |
| `C2`, `C5`, `A5` | Orientation groups, and cells C2 and C5. | On the screen: "5 orientations" and the glyph. |
| `A` | Buffer A, the count A_c, and the group A5. | `A` is Buffer A. The count is "Both". |
| `d` | A corner, and the neighbour cap in `x d`. | `d` is a corner. The repair row shows whole turns; the record keeps its field `d`. |
| `X` | The Target in a cycle, and an axis of the space. | `X` is the Target inside a cycle. Axes appear only as an order: W, X, Y, Z in the legend of a pole. |
| `N` | The total misalignment, "n of N" in D03.28, and a word in `[M, N]`. | On the screen `N` is only the misalignment. The other two occur only in explanations. |
| `c` | A corner, and "some cap" in `N_c`. | `N_c` stays inside formulas. A real cap is written `N(C92)`. |
| `T` and `H` | The generators `T5`, `H0`. | They leave the screen. A turn is written with letters. |
| `r` | A revision, and a rotation in group theory. | `r` is a revision. |
| `#` | A preview, a row number, and a comment in 6cs-1. | Previews and entries lose it. The row number and the comment stay, because they never meet. |
| `S`, "setup" | The glossary runs S backwards first (`terms:434,3269`) but names Prepare as its place (`terms:435`). The editor runs the setup first (`Editor.cs:32`). | Write `P M P′` with P for Prepare. The glossary's `S⁻¹ M S` is the same word with P = S⁻¹. |
| "Turn" and "move" | One rotation, and one recorded letter. | "Move" counts the record; "turn" names what one sees. |
| "Colour" | An identity in the old filter word, and a class of the picture. | "Home cell" for the identity. |
| Marks 1 to 4, letters a to d | Both name corners. | Digits are the solver's marks and appear on keys. Letters are fixed and may stand beside the record. |
| `ν` | A Greek letter that looks like a Latin one. | It appears only as `ν = 0` or in "ν coordinates". There is no `v`; vertices have a capital `V`. |

**6cs-1 source.** Some forms here would also be read by the frozen language, with another meaning: `O30.C3.bad` as access
to a field, `C3(acb)` and `cell(C3)` as calls (`rust/c600-syntax/src/parse.rs:578-590`). `@` is a sign of the language,
too, although it starts no expression (`lex.rs:29-30`). So source and notation never share a line without a visible
difference. The history, the echo of the console and the clipboard always hold real source: `word[+5, +6, +5]`,
`compose`, `menu[91:50]`. The notation stands beside it as a remark that is not selected and not copied.

## 7. Conflicts with frozen clauses

### 7.1 Decided by the owner on 24 December 2026

| No. | Decision | Text that it touches | Kind of change |
| --- | --- | --- | --- |
| 1 | A cap is shown and typed by its cell, `C151`. Raw data keep 150. | D02.12 (`ADR-D02-jumble-research.md:134-143`), D02.32 (`:268`, "Cap 150") | **Real change of frozen text** |
| 3 | The count A is called "Both" on the screen; A_c stays in the theory. | D02.22 (`:208`, framework) | **Real change of frozen text** |
| 10 | Formulas are set in Plex Sans; no maths face. | D01.47 (`ADR-D01-design-system.md:326-329`) | **Real change of frozen text** |
| 6 | `M′` for the inverse. | `terms:434`, `:454`, `:3269`, `:3278` | Glossary |
| 7 | `P M P′`, with P for Prepare. | `terms:434`, `:435`, `:3269` | Glossary |
| 8 | The example of a cell is `C14`. In 0.4 the padded form `C013` belongs to `home` and `current`, where it means C14 (`docs/STRUCTURE_EXPLORER.md:13`, `native/NativeHost.cs:489`). | `terms:246` | Glossary |
| 4 | `N_c` stays, and `N(C92)` names a real cap in a list. | D02.14, D02.15, D02.22 | Compatible: a label is added |
| 5 | "2, 5, 10 or 60 orientations" on the screen; the group names stay in slot ids and in the theory. | D01.77 (`rev4:29`), `terms:547`, `:734` | Compatible while the glyphs stay |
| 11 | "Piece" instead of "identity" on the screen. | D01.65 (`rev4:17`) | Compatible: the record keeps `identity` |

The glossary has one more line behind the owner's words: `terms:516` says "Prepare, Macro and Cleanup", and the owner chose
"Core".

### 7.2 Decided by the owner later on the same day

- **The written form of names and turns:** `O30.C3.bad` and `C3(acb)`, with the plain id and the number of moves beside
  them, as in `O30.C3.bad · piece 1000` and `C3(acb) · 4 moves`.
- **2. Repair columns.** Three columns, "first turn", "neighbour's turn" and "last turn", in place of `x d` and `y z`
  (D02.32, framework: a **real change of frozen text**). The record and the order of the rows stay by x, then d.
- **9. Names in 6cs-1 programs.** The language stays as it is. The editor shows the notation as a remark beside a word or
  an id.
- **12. The palette.** D03.52 stays. 1.0 finds names in the palette and runs no typed turn.

### 7.3 Clauses that stay as they are

| Clause | What it means for the notation |
| --- | --- |
| D02.6, D02.29 | Off the lattice the residuals and the signature are undefined as a whole. No cycle, no `@` and no orientation fact is shown then. |
| D02.22 | n2, n4, n6 and "above 6" stay; pending, incomplete and undefined stay different. |
| D02.28 | The band keeps its marks, the dials for O17 and O28 and the nine fixed dots. The notation adds no text to it. |
| D02.33, D02.34 | A copied repair stays sealed, and a repair may have two steps. |
| D03.28 | Both wordings of the residual stay. |
| D03.47, D03.48 | The keys and radials show the solver's marks. The letters may stand beside the record. |
| D01.14 to D01.16, D01.57 | Two histories. The history and the echo show 6cs-1 source, and partial undo counts recorded moves. |
| D01.65 | The words Net, Strict, passed, failed, unchecked. |

## 8. Words that should stay words

Target, Occupant, Wanted, Buffer A and B in the strip, Next, Home, Captured. Prepare, Core, Cleanup. Net and Strict with
passed, failed, unchecked. Protected. Not exact, undefined, pending, incomplete, unknown. Blocked, closed, at floor, above
floor, covers. Stale. Preview. Star. Layout step. The counts of an effect, and its cycle type. No turn, no moves, none.

A solver meets these all day, and each is a role or a verdict. A letter for them would save a few pixels and would cost a
look at the legend.

## 9. What was checked, and what was not

**Proved by going through every case** (the sets are finite, and the scripts can be run again):

- Each of the 177,120 names of pieces, the same number of positions and the 259,800 slots read back to exactly one object,
  the 600 centres included. A piece, a position and a slot are never taken for one another.
- The rule of 3.3 gives the right place in all 600 cells, for the 432 regions of a cell beside its centre and all 11 turns
  (2,851,200 cases). Without step 2, 544 of the 4,752 cases of each cell would be wrong.
- The translation of 4.4, with the 0.4 reader itself: every filter word with every cell, depth, layer, orbit, piece and
  place, every comparison with every value that matters, and all state words in three states. All choose the same places.
  `&`, `|`, `!` and brackets work alike in both readers, so this covers the whole language, apart from texts over the limits.
  30,000 mixed and 6,000 damaged texts agree as well.
- The 60 menu items are the 60 even rearrangements of 0, a, b, c, d; all 3,600 products agree; and the table of 3.3 holds
  at all 600 caps under the pinned order.

These results can serve the theory book for the **names** and for the **action of the turns**. They do not prove the
grammar, a menu in another order, or that people can read the forms.

**Tried on examples or samples:**

- The commutator, the conjugate, the star with its cycle, both records of `C3(bcd)`, the Net and Strict example, the filter
  counts, both digests, and the orientation facts of the 2-sticker and the 5-sticker example.
- The 41 accepted and 62 refused texts of 4.5.
- The repair rows and the counts of the caps C92 and C151, read from the recorded sample.
- The character lists, against the font files that the look-lab loads.

**Not checked:**

- Whether people read these forms quickly and without error at 11 px. That needs a glance test, against plain ids and
  words, in the real fonts.
- Whether the 1.0 session's own state digest equals `core.state_hash`, which gave the two digests here.
- Any reader in the product: the small reader of 4.5 and the translation of 4.4 are scratch scripts, not program code.
- Other places of the code that may print these concepts. The table names the places that were read, not all places.
- Examples marked *(not computed)* or named as examples.
