//! FREEZE-01 through a module run (LG2.19's storage row; IR draft): the writer and the reader are separate packages,
//! each verified, approved and loaded alone, and run against one store through the module run's hosts. The boundary
//! checks the type the writer declared against the type the reader's read declares before the read, so the check
//! holds on this route as on a bare boundary.

mod support;

use c600_run::boundary::{Place, Store};
use c600_run::meter::Outcome as Ended;
use c600_run::provenance::{Author, Profile};
use c600_run::stored::EXACTNESS_VIOLATION;
use c600_run::value::{equal, Value};
use support::*;

const WRITER: &str = "export fn save() -> Unit effects [workspace] {\n    \
    return write_workspace<Display<Nat>>(\"r\", display_if(approx_less(approx53(1), approx53(2)), 1, 2));\n}\n";

const READER: &str = "export fn peek() -> Nat effects [snapshot] {\n    \
    return if(exact_eq(read_snapshot<Nat>(\"r\"), 1), 10, 20);\n}\n";

const DISPLAY_READER: &str =
    "export fn peek() -> Display<Nat> effects [snapshot] {\n    return read_snapshot<Display<Nat>>(\"r\");\n}\n";

fn run_alone(body: &str, function: &str, engine: &mut Engine, store: &mut Store) -> c600_run::interp::Run {
    let source = module("m", &[], &[], body);
    let ready = ready(&package(&source, &[]), entry(function, Author::Own, Profile::Research))
        .unwrap_or_else(|r| panic!("{r:?}"));
    run(&ready, function, vec![], vec![], engine, store).unwrap_or_else(|r| panic!("{r:?}")).run
}

/// FREEZE-01: the exact reader of a stored display value stops at its read with `LG2:type.exactness_violation`, and
/// the reader that keeps the qualifier takes the value.
#[test]
fn freeze_01_a_module_reader_cannot_erase_a_stored_display_qualifier() {
    let (mut engine, mut store) = (Engine::fixture(), Store::default());
    let wrote = run_alone(WRITER, "save", &mut engine, &mut store);
    assert_eq!(wrote.summary.outcome, Ended::Completed, "{:?}", wrote.summary.stop);
    assert!(store.types.contains_key(&Place::Workspace("r".into())));
    let read = run_alone(READER, "peek", &mut engine, &mut store);
    assert_eq!((read.summary.outcome, read.summary.code), (Ended::Error, Some(EXACTNESS_VIOLATION)));
    assert!(!engine.served.iter().any(|row| row == "r"), "the engine is not asked");
    let kept = run_alone(DISPLAY_READER, "peek", &mut engine, &mut store);
    assert_eq!(kept.summary.outcome, Ended::Completed, "{:?}", kept.summary.stop);
    assert!(equal(kept.value.as_ref().expect("a value"), &Value::int(1)));
}
