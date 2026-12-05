//! The syntax and IR freeze's rename (freeze packet section 1.4, FREEZE-18): a source file whose edition is the
//! draft `6cs-draft-1` is refused with `LG1:syntax.edition_unsupported`. The file is not rewritten; the fixture keeps the
//! draft build's bytes (`tests/fixtures/draft-identifiers/`).

use c600_syntax::{code, parse, EDITION};

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/draft-identifiers/source.6cs");

#[test]
fn a_draft_edition_source_is_refused() {
    let bytes = std::fs::read(SOURCE).unwrap_or_else(|e| panic!("cannot read {SOURCE}: {e}"));
    assert!(bytes.starts_with(b"edition \"6cs-draft-1\";\n"), "the fixture keeps its draft bytes");
    assert_eq!(EDITION, "6cs-1");
    let parsed = parse(&bytes);
    let codes: Vec<_> = parsed.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [code::EDITION_UNSUPPORTED]);
    assert!(parsed.items.is_empty(), "nothing after the header is read");
}
