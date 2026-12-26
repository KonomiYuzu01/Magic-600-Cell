//! K2, the places of the live solve's parts: what holds for all of their rows together. Each test is one case that must
//! never happen; each row's own tests stand with its package (`roles.rs`, `setups.rs`, `chords.rs`).

use c600_command::keys::default_specs;
use c600_command::{code, Overlay, Table};

/// The rows that name a role, fill the draft or say where a turn goes.
const OWN: [&str; 8] = [
    "orbit.switch",
    "buffer.assign",
    "protection.orbit.unlock",
    "input.destination.set",
    "operation.phase.select",
    "setup.search",
    "setup.row.use",
    "operation.cleanup.from_prepare",
];

/// Never: a language module takes the place of one of these rows.
#[test]
fn no_entry_serves_a_row_of_the_layer() {
    let mut table = Table::h08().with_drafts();
    for row in OWN {
        let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
        assert_eq!(table.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
}

/// Never: one of the two new rows gets a default key past the key table's own check of doubles.
#[test]
fn the_setup_rows_have_no_default_key() {
    let specs = default_specs();
    assert!(specs.iter().any(|spec| spec.command == "session.undo"), "the list of the default keys");
    assert!(!specs.iter().any(|spec| spec.command.starts_with("setup.")));
}
