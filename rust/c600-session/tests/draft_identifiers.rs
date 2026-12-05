//! The syntax and IR freeze's rename (freeze packet section 1.4, FREEZE-18): a run record whose seed names the draft
//! generator `sha256-counter-draft-1` is refused with `PS2:input.persistence_version`. The stored bytes stay as they
//! are; the fixture keeps the draft build's bytes (`tests/fixtures/draft-identifiers/`).

use c600_session::persist::codes::VERSION;
use c600_session::persist::run::{Record, GENERATOR};

const RECORD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/draft-identifiers/run-record.json");

#[test]
fn a_draft_generator_seed_is_refused() {
    let bytes = std::fs::read(RECORD).unwrap_or_else(|e| panic!("cannot read {RECORD}: {e}"));
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("\"algorithm\":\"sha256-counter-draft-1\""), "the fixture keeps its draft bytes");
    assert_eq!(GENERATOR, "sha256-counter-1");
    assert_eq!(Record::read(&bytes).expect_err("a draft seed is read").code, VERSION);
}
