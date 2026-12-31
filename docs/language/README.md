# 600 Cell Script: language product documentation

This folder is the complete documentation of the 600 Cell Script language product (D0, LP6 milestone 2). PHS.34 in
[chapter 12](../architecture/1.0/language/architecture/12-phases-and-conformance.md) lists what it must hold: all
shipped modules, principle records, errors, glossary, supported data and migration outcomes. Each part below is either
generated from its source by a checked generator or written by hand and checked for its links, codes and paths.

Status: **draft for the language-product freeze.** It documents the sources at the commit it is checked in with. It
makes no Windows, DirectX, input, long-session or performance claim: every check here is a headless source check.

## Contents

| Part | Page | Made by | Checked by |
| --- | --- | --- | --- |
| Shipped modules | [Module reference](reference/README.md): one page per `.6cs` module, with each function's signature, effects, capabilities, grant rows and declaration | generated from checked metadata by `c600-docs` (EV5.2) | `rust/c600-docs/tests/d0_docs.rs` |
| Principle records | [Principle records](principles/README.md): one page per record, with its admission state | generated from the record files by `c600-docs` (EV5.3) | `rust/c600-docs/tests/d0_docs.rs`; the records themselves by CT-LB6-01 |
| The built-in setup search | [Its principle record](setup-search.md), with its boundary class: the program's own search for a way to a named place, which is no language module | by hand | `tools/language/docs.py --check`, which resolves every cited test |
| Errors | [Error catalogue](errors.md): every chapter 13 code with its form, category, retry, rule source and the crates that raise it | generated from chapter 13 by `tools/language/docs.py` | `tools/language/docs.py --check` |
| Glossary and learning path | The [glossary](../progress/1.0/glossary/glossary.md), with the [learning path](../progress/1.0/glossary/glossary.md#learning-path-ev56) of EV5.6 at its end | generated from `terms.json` and `learning-path.json` by the glossary's `build.py` (LP4-11) | `build.py --check` (EV5.10) |
| Supported data | [Supported data](supported-data.md): model identities, the language edition, IR and executor contract, and every record format with its access | generated from the product inventory, the model manifest and FP.4 by `tools/language/docs.py` | `tools/language/docs.py --check` |
| Migration outcomes | [Migration outcomes](migration.md): what each part of a 0.4 session becomes in 1.0, the importer's exit statuses and codes, each outcome with the test that shows it | by hand, from the importer's final code (LP6 milestone 1) | `tools/language/docs.py --check`, which resolves every cited test |
| Boundary policy | [Boundary policy](policy.md): the policy table in force with its identity, the classes and the base tier with every ruling | generated from the table and base tier by `tools/language/docs.py` | `tools/language/docs.py --check` |
| The language | [The language at a glance](language.md), linking the syntax and IR freeze packet | by hand | `tools/language/docs.py --check` |
| Reading this documentation | [How to read it](guide.md) | by hand | `tools/language/docs.py --check` |

The boundary policy is PHS.34's fourth product; it is documented here because a solver writing a tool needs it.

## Regenerating

From the repository root:

```text
cd rust && C600_DOCS_BLESS=1 cargo test --locked --offline -p c600-docs --test d0_docs && cd ..
python tools/language/docs.py --write
python docs/progress/1.0/glossary/build.py --check
```

Without `C600_DOCS_BLESS` the first command checks instead of writing; `--check` does the same for the second. A
generated page is never edited by hand: change its source and regenerate.

## Where the rules are

The language's contracts are the frozen architecture in
[`docs/architecture/1.0/language/architecture/`](../architecture/1.0/language/architecture/), chapters 00 to 13. This
documentation explains and indexes them; where it and a chapter differ, the chapter holds, and the difference is a
documentation bug.
