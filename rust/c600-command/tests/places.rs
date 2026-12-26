//! K2, the places of the live solve's missing parts (draft): rows that are prepared and not built. Each test is one case
//! that must never happen. A package that builds a row takes it out of `prepared` and tests it on its own.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use c600_command::keys::default_specs;
use c600_command::layer::{roles, solving};
use c600_command::{code, Caller, CommandLayer, Invocation, MemoryStore, Overlay, Secret, Shell, Status, Table};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

const SECRET: [u8; 32] = [7; 32];

/// The rows that have a place in `layer/roles.rs` and `layer/setups.rs`, or in the host, with arguments of their forms.
fn prepared() -> Vec<(&'static str, Value)> {
    let one = |name, value| json::object([(name, value)]);
    let role = Value::String("A".into());
    vec![
        ("orbit.switch", one("orbit", Value::Int(3))),
        ("buffer.assign", json::object([("role", role), ("position", Value::Int(7))])),
        ("protection.orbit.unlock", json::object([("orbit", Value::Int(3)), ("confirm", Value::Bool(true))])),
        ("setup.search", one("for", Value::String("target".into()))),
        ("setup.row.use", one("row", Value::String("{\"node\":1}".into()))),
        ("operation.cleanup.from_prepare", one("draft", solving::draft_ref())),
        ("input.destination.set", one("destination", Value::String("draft".into()))),
        ("operation.phase.select", one("phase", Value::String("Core".into()))),
    ]
}

fn layer() -> (CommandLayer, Shell) {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let kernel = KERNEL.get_or_init(|| Arc::new(Kernel::load(&assets).unwrap()));
    let (start, free) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let layer = CommandLayer::new(kernel.clone(), table, Secret::fixed(SECRET), store, "solve", start, free);
    (layer, Shell::new(Secret::fixed(SECRET), "shell"))
}

/// Never: a row that is only prepared runs, writes a record, takes an undo step or is offered as if it could run.
#[test]
fn a_prepared_row_is_refused_as_before_and_leaves_nothing() {
    let (mut layer, mut shell) = layer();
    let before = (layer.revision().clone(), layer.records().clone(), layer.store().log.len());
    for (row, args) in prepared() {
        let words = format!("`{row}` is not built in the headless layer");
        for answer in [layer.availability(row), layer.availability_for(row, &args)] {
            let why = answer.unwrap_err();
            assert_eq!((why.code, why.detail.as_str()), (code::ROW_NOT_BUILT, words.as_str()), "{row}");
        }
        let answer = shell.invoke(&mut layer, row, args.clone()).unwrap();
        assert_eq!(answer.status.code(), Some(code::ROW_NOT_BUILT), "{row}: {:?}", answer.status);
        let run = Invocation {
            command: format!("run/{row}"),
            row: row.into(),
            args,
            token: None,
            epoch: layer.revision().epoch,
            budget: None,
        };
        let answer = layer.invoke(&Caller::Runtime { run: "stray".into() }, run);
        assert!(!matches!(answer.status, Status::Completed(_) | Status::Running(_)), "{row}: {:?}", answer.status);
        let now = (layer.revision().clone(), layer.records().clone(), layer.store().log.len());
        assert_eq!(now, before, "{row} left something");
    }
    let palette = shell.read_palette(&layer).clone();
    for (row, _) in prepared() {
        let entry = palette.entries().iter().find(|entry| entry.row == row).expect(row);
        assert_eq!(entry.availability, Err(code::ROW_NOT_BUILT), "{row}");
    }
    assert_eq!((roles::working_orbit(&layer), roles::buffers(&layer)), (None, [None, None]));
}

/// Never: a language module takes the place of a row that decides a role or fills the draft, before the row is built.
#[test]
fn no_entry_serves_a_row_that_waits_for_the_layer() {
    let mut table = Table::h08().with_drafts();
    for row in &prepared()[..6] {
        let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
        assert_eq!(table.serve_row(row.0, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{}", row.0);
    }
}

/// Never: one of the two new rows gets a default key past the key table's own check of doubles.
#[test]
fn the_setup_rows_have_no_default_key() {
    let specs = default_specs();
    assert!(specs.iter().any(|spec| spec.command == "session.undo"), "the list of the default keys");
    assert!(!specs.iter().any(|spec| spec.command.starts_with("setup.")));
}
