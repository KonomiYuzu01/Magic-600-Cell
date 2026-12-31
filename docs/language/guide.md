# How to read this documentation

This page explains the generated pages of the [language product documentation](README.md): what each field means,
which rule it comes from, and what a page does not say. Terms link to the
[glossary](../progress/1.0/glossary/glossary.md); the contracts are the frozen chapters of the
[language architecture](../architecture/1.0/language/architecture/).

## A module's reference page

Each page under [`reference/`](reference/README.md) is generated from one shipped module's source after the source
parses, lowers and checks with no finding (EV5.2). No signature on it is written by hand, so a page and its source
cannot disagree: when the source changes, the page is regenerated or the docs check fails.

- **Source** is the SHA-256 of the module's source bytes, the digest an `import` names.
- **Closure** is the digest of the module's manifest and lock (LG5.3) under the identities on its **Supports** lines.
  A module whose principle record binds it to an identity is shown with that identity. Every other module has no
  recorded identity, so its page names no closure rather than a digest of a manifest nobody declared.
- **Edition**, **IR** and **contract** name the language edition the source declares, the IR version it lowers to and
  the execution contract the interpreter runs (LG1, LG4).
- **Capabilities requested** are the module header's `requires` list (LG3).
- Each function's heading is its signature as the checker types it. `export` marks what another module or the host
  can call; the other functions are the module's own helpers.
- **Declared effects** are the effect list the source writes, or "none declared". **Inferred effects**,
  **Capabilities** and **Grant rows** are what the checker finds the function performs, needs and reads, calls
  included (LG3.2). A grant row names a kernel read row the function reads, such as the orbit table.
- **Reads state** says whether the function reads state-derived data under capability separation (LQ21, RTE.24).
  It is computed with the checker's policy at this build; the boundary policy that decides which tools may read state
  in a solving session is chapter 07's, with overlay OV-5.
- **Declaration** is the declaration's place in the source: the source digest, line, column and byte range.
- Comment lines directly above a declaration are carried as written.

A signature that takes `MenuWord` expects letters of the run's pinned jumbling menu. You can
[make a letter](language.md#making-a-menu-letter) with `menu[2:5]` or compute its indices with `turn(cap, item)`.
The constructor is pure. If either index comes from a state read, the function still reads state.

## A principle record's page

Each page under [`principles/`](principles/README.md) shows one record file, named by its digest, with the state
its admission against the module's current decomposition gives (LB6.1, LB6.2):

- **current**: the record is complete, bound to this module's source and closure, and written against the module's
  current decomposition;
- **stale**: the record is complete and bound, but the decomposition changed, so every hand-written part is stale
  until a person rewrites it;
- **refused**: the record is incomplete or bound to other source.

The record's parts follow chapter 03's `PrincipleRecord` and EV5.3: the **specification** of each entry (its
function, domain, what an empty or negative answer means and what lies outside its scope), the **justification** with
each statement's evidence, a **worked instance** on the real geometry with its fixture, and what a person writes
**by hand**: the step map between the decomposition and the derivation, the reason, a failure example, the
prerequisites and the leaf specifications. The **binding** ties the record to the module's source, closure, model
identity and decomposition digests.

A record supplies the means of understanding a tool's principle. Nothing the software records establishes that a
person understands it (EV5.16), and a cited statement's word is that statement's own, never the word of a shown answer
(EV5.3). A completed empty repair list concerns the named cap and the admitted repair shape only; it never asserts that
no solving step exists, and a cut-off job has no completed empty answer (EV5.3, KN7.4).

## An error

Every error carries a code `SOURCE:category.slug`: the component that raises it, one of sixteen categories, and a
slug (ERR.2). The [error catalogue](errors.md) lists every code of chapter 13's registry.

- The **form** says where the error occurs: a `diagnostic` on source, a `refusal` returned to the caller, a `stop`
  inside a job outcome, a `freeze` that stops execution pending recovery, or a `status` in a frame report (ERR.9).
  A refusal changes no authoritative state.
- The **category** says whether a corrected or renewed request can succeed, and gives the default **retry**:
  `never`, `after_refresh`, `after_user_change`, `after_reconnect` or `after_user_request`. A retry value says when a
  new request is eligible. Nothing retries automatically (ERR.11, ERR.14).
- A reserved or retired code is listed with its status and is never raised.
- An error message states what happened, why, and what the solver can do. It never tells the solver which twist or
  correction to choose (ERR.13).

## Words of evidence

Where a page shows a claim's standing, its statement, scope, basis, check and job outcome stay separate fields
(EV5.13, chapter 06). An explanation shows the check beside the word and says so where no human review or formal proof
is recorded. A fixture pass is source evidence for its instance; it proves no universal lemma and records no human
comprehension result (EV5.4).

## What this documentation does not claim

- Every check behind it is headless. It is no Windows, DirectX, input, long-session or performance evidence; those
  checks run in stage 3's full acceptance on the release candidate.
- Research conjectures, unsupported future editions and features outside the 1.0 cut are not documented as passed
  (PHS.37). A research-profile module is documented as shipped code, not as a proved result.
- The theory book, proofs and stage research records live in the repository and stay out of the shipped software
  (EV5.17); this documentation links the frozen contracts and does not restate them.
