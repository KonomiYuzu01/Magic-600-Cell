# The language at a glance

600 Cell Script (`.6cs`) is the language that tools above the kernel are written in (owner, 6 November 2026, LQ5).
This page is a short overview with links to where things are defined. The frozen architecture chapters hold the
contracts. The syntax and IR as built are in the
[syntax and IR freeze packet](../progress/1.0/language-ir-freeze-packet.md).

Status: **the edition `6cs-1`, the IR `c600-ir-1` and the executor contract `lp1-exec-1` are frozen** (the owner
signed the syntax and IR freeze on 6 December 2026; the freeze packet's section 1.4 lists the renames). The example
below is copied from the source and the generated pages are regenerated from the sources, so all of them show the
names the sources carry.

## What a module looks like

A module is one source file. It opens with its edition and its header, which names the module and the capabilities it
requires; then come its declarations. Here is the whole of the base library's
[`words`](reference/words.md) module ([source](../../rust/c600-library/src/words.6cs)):

```text
edition "6cs-1";
module words requires [];

export fn power(w: Word, n: Int) -> Word effects [] {
    return match exact_eq(n, 0) {
        true => word[];
        _ => match exact_less(n, 0) {
            true => concat(inverse(w), power(w, exact_add(n, 1)));
            _ => concat(w, power(w, exact_add(n, -1)));
        };
    };
}
```

- The syntax is candidate A, with braces (LQ13, owner, 16 November 2026). The formatter's layout is canonical: each
  form formats the same way every time (CT-LG1-03).
- A declaration is a `fn`, `view`, `command` or `contract`. `export` makes it callable from another module or the
  host. The [module reference](reference/README.md) lists every shipped module's declarations.
- `effects [...]` declares what a function may do, such as `snapshot` (read the puzzle state) or `view` (publish a
  view). The checker infers each function's effects, capabilities and kernel read rows, calls included, and refuses a
  function that does more than it declares, with `LG3:effect.undeclared` (LG3.2). The reference pages show the declared and the inferred lists side
  by side.
- Numbers are exact: `exact_add`, `exact_eq` and `exact_less` work on exact values. An approximate value cannot become
  an exact one by accident (LG2).
- Modules import each other by the SHA-256 digest of the imported source, so an import names exact bytes (LG5).

## Types

The freeze packet's section 1.1 lists the forms. In brief:

- base types such as `Nat`, `Int`, `Bool`, `Text`, `Word`, lists and records;
- the identity tower: `Piece<P>`, `Sticker<P>`, `Slot<P>`, `State<P>`, `Verdict<P,L>`, `Partial<T>`, `Holds<P,G>`,
  `Cost<P,U>` and the others, indexed by the puzzle `P` (`Full` or `Jumbling`), a level `L` and a goal `G`. The checker
  refuses a value of one puzzle or level where another is expected, with a chapter 13 code such as
  `LG2:type.identity_mismatch` or `LG2:type.level_mismatch`;
- sum types declared with `type`, with one constructor per line, and `match` over constructors;
- jumbling rotation requests (`RotationRequest`), resolved through the pinned menu.

A program never builds evidence. Verdicts `yes` and `no`, certificates, derivations and the reachability claims
`witnessed`, `by_theorem` and `refuted` are the host's: a program passes them on and can match on them, and the checker
and the loader refuse a program that constructs one. A program builds `unknown`, and the `open` or `promised` claim
that `import` takes, which the host then checks (freeze packet, section 3; Astra IR-07, FREEZE-05).

## Making a menu letter

Use `menu[2:5]` when you know the indices in advance. Use `turn(cap, item)` when your script computes them.
For example, `turn(exact_add(1, 1), exact_add(3, 2))` makes the same one-letter `MenuWord` as `menu[2:5]`.
Both arguments must be exact natural numbers. Counting starts at zero.

The run stops at the call if either number is 600 or greater and shows which number failed.
Even a pair below 600 must belong to the run's pinned jumbling menu. You can combine letters with `concat`
or pass the word to a [word check](reference/jumble_word_checks.md). Making the word turns nothing.
Whether every turn is possible from a particular state takes a separate check. A standard puzzle `Word`
uses a different alphabet.

## What a program may do

- **Read state or prepare previews.** Under capability separation (LQ21, RTE.24), a program that reads state-derived
  data cannot also prepare a solving preview, with one exception: on 600-cell-Full one command of the solver's own tool
  may do both, unless it uses a module that is neither its own nor shipped, and its preview says that it read the state
  (owner, 31 December 2026). The boundary policy that decides what a solver's own tool may call in a solving session is
  chapter 07's, with overlays OV-5 and OV-9. A long answer is read in portions, for observation only (OV-10).
- **Never commit.** A program cannot change the puzzle itself. It proposes, and the solver's explicit action commits
  (LG3.4).
- **Run within a budget.** Every run is metered, and a job that runs out stops with a typed outcome, never with an
  empty or negative answer it did not finish (KN7). At the limit of its steps or its time a script's run first stands with
  what it has: one press of the solver ("Run on" in Script panel 1) gives it as much again, and the solver's stop ends it
  (OV-11).
- **Run on route RT1.** The language's own interpreter runs over the typed IR, in a runtime process of its own, with
  the engine and the interpreter's host in Rust (LQ8, LQ9; RTE.17, RTE.21).

The human-solve boundary holds throughout. Tools may track, analyse, check, protect and reuse the solver's own macros,
but the program never chooses or outputs a solving macro by itself and never executes without the solver's action.

## Where to go next

- The [module reference](reference/README.md) and the [principle records](principles/README.md) of every shipped
  tool and library module.
- The [error catalogue](errors.md), for any code you meet.
- The [glossary and learning path](../progress/1.0/glossary/glossary.md), which take a solver from using tools to
  writing them.
- [How to read this documentation](guide.md).
