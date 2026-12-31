# What the solver of a long unit knows besides its level's cards

`cards.known` puts the part of the unit behind the cards of its level, and the driver sends both as "What you know". A person who starts
such a work knows the method and the tools; without this the first run spent its hours on finding out what the program can be asked.
Only the method and the tools stand here: no macro, no seed, no place of the scramble, and no result that somebody has found. A change is
read for a hint before its digest is renewed in `check.py` (`SEEN`).

## Scripts, for both units

<!-- scripts:start -->
Scripts of your own. The Modules list of the script editor begins with two examples for the open puzzle: one with every read that your
scripts may make here, each with its result type written out, and one that draws. Each opens as a script of your own and runs as it is. Copy
what you need from it, and change it. A read whose type is written differently is refused, so copy the type too.
What stands behind a # is a comment. The only loop is `repeat(times, start, fn(state) -> state)`: the state is a record that you hand on. The
fields of a record stand in the order in which its type names them. A function
is `fn`, a command that you can run is `export command`, and a drawing is `export view`. A run stands still after 2,097,152 steps or 60 seconds:
one press of Run on in Script panel 1 gives it as many again, and Stop ends it. Go through groups and counts, not through a hundred thousand
pieces one by one.
A long answer can be read in portions, at most 4,096 entries at a time. On the standard puzzle `positions` and `labels` take
`record { from = 0, limit = 1000 }` in place of the list and answer `record { entries, next }`: at most so many entries from that number on, and in
`next` where the next portion begins, or -1 after the last one. A script that reads them so only observes: it prepares no preview and returns no word.
On the standard puzzle one command of your own may read the state, work out a word and prepare its preview with
`propose(word, target("operation.preview"))`. The preview then says that the script read the state. You look at it and commit it yourself. A run
prepares one preview, and `concat` joins many parts into one word, so one preview can do the work of a hundred or more. On the jumbling puzzle
a script reads or draws, and prepares no preview. A copy of a built-in tool, and a script of yours that uses one, either reads or prepares, never both, and an imported
script prepares nothing. The Copy button beside a result gives the whole value as a script writes it, so you can hand it to another script.
A script can import the program's own modules but not another file of yours, so copy the functions that you need again.
After the program was closed, or another solve was open, a script has to be opened, checked and activated again before it runs.
Plans, notes and reports are documents too: a new script document takes any text, whether it is a program or not, and `file.document.save_as`
keeps it under a name. Save after every change. What is not saved is gone when the program closes. Opening another solve closes the
tabs, and asks first about what is not saved.
A drawing is one record that `publish_view` gets, and the run then returns nothing else. Its `layout` is `xy`, `table` or `caps`. `rows` is
a list of records of your own; `x`, `y`, `size`, `value`, `label` and `status` each name the column of `rows` that they show, or are "".
`value` colours the marks: `cuts` are its rising limits and `ink` has one colour more than `cuts`. `radii` are the limits for `size`. `kind`
says what a mark stands for (`none`, `piece`, `cap` or `step`) and `link` names the column with its number. `edges` joins rows by their
place in the list, and `v` is 1. A drawing has at most 4,096 rows of at most 12 columns. If your function has one parameter `List<Nat>`,
mark rows in the drawing and run it again with them.
<!-- scripts:end -->

## ES

<!-- ES:start -->
The method, orbit by orbit. A solve takes one orbit at a time, and a finished orbit stays finished whenever an operation has ended.
1. The seed. For each orbit you need one word whose complete effect moves exactly three pieces of that orbit and nothing in an orbit that is
finished. A commutator of two turns whose caps share little is the first thing to try; a commutator of such a word with a further turn is the
next. A script that reads `effect` tries thousands of pairs in one run. What the word does to orbits that are not finished does not matter,
so an orbit whose word disturbs another comes before that other one. `seed_report` of the module `seeds` says what a word moves in one orbit
and which others it touches. A turn has a number from 1 to 1,200, and no function makes a turn from its number: type `word[n]`
for each number `n` that you want into a list once, and go through the list.
2. The buffers. Two places of the orbit, A and B, are kept free for the work. The star of a target X carries A to B, B to X and X to A; its
inverse carries A to X, X to B and B to A. It is the setup undone, then the seed, then the setup, where the setup carries the seed's third
place to X and leaves A and B alone. `star_word(setup, relocation, seed)` of the module `recipes` puts such a word together, and with
the inverse seed its inverse.
3. The setups. The program has a tested table of setups for every place of every orbit. Setup search in the window lists them for the
target, and a script reads them with `setups_for` of the module `guarded_setups`, given an orbit and a position: the two buffers and each
setup as a word. You need no search of your own for that. A seed with other places is first moved by a relocation, so that it cycles A, B
and the place from which these setups start: the one that has a setup with the node 0, which is no turn at all.
4. Placing. The piece in A that belongs at X goes home with the inverse star of X, and the piece in B that belongs at X with the star of X;
what stood at X is then in the other buffer. So a chain of stars follows a whole cycle of the orbit without a choice in between, and a reader
can go over all places of the orbit and return the targets of all cycles in one list. When the buffers hold their own pieces, a star at any
place that is still wrong opens the next cycle.
5. Batches. All stars of an orbit, or as many as fit, go into one preview. Its complete effect says before you commit how many pieces of the
orbit come home and whether a locked thing moves.
6. Frames. When every piece of the orbit is in its place, pieces that are turned wrongly are corrected: a star and the inverse star of the
same place with another setup turn the piece there and pass the inverse turn on to a buffer. Then buffer A, then buffer B. What stays in the last
buffer is limited by the orbit; a commutator of two such corrections turns it alone.
7. Lock the orbit, then go to the next one. The scripts stay the same, and only the orbit, its seed and its buffers change.
The scripts do the repeated work, and you decide and look. After the first orbit each further one should take a few previews and little new
thinking. If one step costs you many decisions, stop and change the script. When you write down times, reckon with those of a person.
<!-- ES:end -->

## EJ

<!-- EJ:start -->
The jumbling puzzle, for a researcher. A jumble twist can leave pieces off the lattice. Each piece has an exact pose, and the pieces with
one exact pose are read together as a unit. The height of a piece says how far its pose lies from the lattice, once on its left and once on
its right side; 0 and 0 is on the lattice. A cap is blocked when a piece lies across its cut, and these pieces are its straddlers. The
program gives exact values for the state on the screen, and never says which turn is good.
What your scripts can read of the state: `heights` (each exact pose off the lattice with its number of pieces, its domain, its branches and
its two heights), `height_counts` (how many pieces have which height), `units` (the units with their members), `rim_summary` (for every cap
its status and what lies along its rim), `covers` (for one cap that can turn, the 80 caps that meet it; a blocked cap gives the status `error`), `straddlers` (for one cap the pieces across its
cut), `nu` (defined only on the lattice), `protection`, `replay` (what a word of turns does step by step, without doing it) and `journal`.
`heights`, `units` and `rim_summary` can be read in portions with `record { from = 0, limit = 100 }`, and `covers` and `straddlers` with
`record { cap = 7, from = 0, limit = 100 }`: the answer is the same with its long list cut, and `next` says where the next portion begins.
`snapshot<Jumbling>()` gives the whole state, and `project`, `digest`, `compare`, `derive`, `reachability` and `check` work on it. For exact
numbers there are the type `Q5` and the modules `quadratic`, `trees`, `orbits`, `recipes`, `seeds` and `words`. The reads for
positions, labels, effects and setups belong to the standard puzzle and are refused here. So are the program's own jumble modules, the check
of a whole word, the survey of all caps and the list of repairs: you see those in their panels. A script that you own prepares no preview
on this puzzle; you turn by hand, and every turn can be taken back.
Ways to work. Ask for the counts first, and put them into a table. Draw what you suspect, mark what stands out, and run the script again
with the marked rows. Look at the same thing on the puzzle: the views can show one height or one domain at a time and colour by contact,
height or lattice, and there are a cap map with a threshold, a cut slice and the raw view of a named cap, and two charts of all caps. The
piece filter and the practice copy belong to the standard puzzle and are off here.
Then try a turn, see what of your statement stays true, and take the turn back.
What a result is. A statement with exact words: for which states it is said, under which conditions, and what holds then. It has to be more
than a number of this one state, so test it on several states and look for the case that would break it. New solve makes one: the jumbling
puzzle, mixed, with the number of jumble steps that you choose. Resume has a button that leads back to the solve before, with its history.
Then give either a proof, or an exact check with a list of what it covers. A script of yours checks the conditions and the statement on
whatever state is open. Drawings go with their session, so keep their scripts, and write the statement, the question behind each view and
what supports it into your document while you work. When you write down times, reckon with those of a person.
What you hand in. Five files, saved in the program under these names. `plan.6cs`: save it before your first turn on the puzzle and leave it
as it is; later remarks go into the report. `document.6cs`: the statement and what supports it. `views.6cs`: a module of the name `views`
that requires nothing and exports your views; save it before you run a view from it, and run at least one of them after your last save
of it. `checker.6cs`: a module of the name `checker` that requires and imports nothing and exports
`command check(page: Nat) -> record { cases: Nat, covered: Bool, done: Bool, holds: Bool } effects [snapshot]`. It reads the open state and
is run page by page from page 0, at most 600 pages, until `done` is true. `covered` says that the state meets your conditions, `holds` that
your statement is true on it: a page answers true for both unless it found otherwise, and `cases` counts what it checked. `report.6cs`:
the report. If your result is a case that breaks a rule, save the rule as `rule.6cs` before you reach that state and leave it as it is, let
the checker test the rule, and begin `document.6cs` with the line `# EJ counterexample`.
<!-- EJ:end -->
