//! FREEZE-01 (LG2.19's storage row at a read; IR draft): a writer and a reader admitted as separate programs share one
//! store. The checker of the reader alone does not see the writer, and run-time values carry no qualifier, so the run
//! checks the type the writer declared against the type the read declares before the read is performed, on both
//! paths of a snapshot read: a workspace record the boundary's store serves, and a value the engine serves when the
//! store holds no such record.

use std::collections::BTreeMap;

use c600_check::{check, separation, Policy};
use c600_digest::sha256;
use c600_ir::{QTy, Ty};
use c600_run::boundary::{Boundary, Context, Pins, Place, Store, Stored};
use c600_run::interp::code::NONCANONICAL_VALUE;
use c600_run::interp::{load, Host, Loaded, Options, Request, RowTariff, Run, Sink};
use c600_run::meter::code::NOT_GRANTED;
use c600_run::meter::{Amounts, Outcome};
use c600_run::provenance::{self, field, Author, Pin, Producer, Profile};
use c600_run::stored::{EXACTNESS_VIOLATION, TYPE_MISMATCH};
use c600_run::tower::SumTy;
use c600_run::value::{equal, Value};
use c600_syntax::{lower, parse};

const WIDE: Amounts = Amounts { steps: 1 << 40, kernel_cost: 1 << 40, memory: 1 << 40, output: 1 << 40 };

const HEAD: &str = "edition \"6cs-1\";\nmodule m requires [];\n\n";

/// The writer of the checker's fixture (`l1_a_read_at_a_type_variable_keeps_a_display_qualifier`): a number chosen
/// under approximate control, stored in a typed display field.
const WRITER: &str = "export fn save() -> Unit effects [workspace] {\n    \
    return write_workspace<Display<Nat>>(\"r\", display_if(approx_less(approx53(1), approx53(2)), 1, 2));\n}\n";

/// An exact writer of the same record.
const EXACT_WRITER: &str =
    "export fn save() -> Unit effects [workspace] {\n    return write_workspace<Nat>(\"r\", 1);\n}\n";

/// The reader, checked alone: it declares an exact number and steers an exact branch with it.
const READER: &str = "export fn peek() -> Nat effects [snapshot] {\n    \
    return if(exact_eq(read_snapshot<Nat>(\"r\"), 1), 10, 20);\n}\n";

/// A reader that keeps the qualifier.
const DISPLAY_READER: &str =
    "export fn peek() -> Display<Nat> effects [snapshot] {\n    return read_snapshot<Display<Nat>>(\"r\");\n}\n";

/// A generic reader with a display slot.
const DISPLAY_GENERIC: &str =
    "export fn peek<T>() -> Display<T> effects [snapshot] {\n    return read_snapshot<Display<T>>(\"r\");\n}\n";

/// A reader of another base type.
const TEXT_READER: &str = "export fn peek() -> Text effects [snapshot] {\n    return read_snapshot<Text>(\"r\");\n}\n";

/// The engine side: values by query with the type it holds each under (none for state data), and every query asked.
#[derive(Default)]
struct Engine {
    held: BTreeMap<String, (Value, Option<QTy>)>,
    asked: Vec<String>,
}

impl Host for Engine {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Ok(RowTariff { kernel_cost: 9, result_bound: 4096 })
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::Snapshot { query, .. } => {
                self.asked.push(query.to_string());
                self.held.get(*query).map(|(v, _)| v.clone()).ok_or(NOT_GRANTED)
            }
            _ => Err(NOT_GRANTED),
        }
    }

    fn sink(&mut self, _: &Sink, _: &Value, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        Ok(())
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        match request {
            Request::Snapshot { query, .. } => self.held.get(*query).and_then(|(_, ty)| ty.clone()),
            _ => None,
        }
    }
}

fn contract() -> Pin {
    Pin::of("fixture-1", b"p3 fixture capability contract 1\n")
}

fn checker() -> Pin {
    Pin::of("m1-draft", b"c600-check fixture\n")
}

/// Parses, lowers, checks and loads one module alone; gives the entry's static state-read fact.
fn build(source: &str, entry: &str) -> (Loaded, bool) {
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty(), "{:#?}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|e| panic!("{e}"));
    let report = check(&lowered.program).unwrap_or_else(|e| panic!("{e}"));
    assert!(report.is_admitted(), "{:#?}", report.diagnostics);
    let reads = separation(report.summary("m", entry).expect("the entry"), &Policy::interim()).reads_state;
    (load(&lowered.program).unwrap_or_else(|r| panic!("{r:?}")), reads)
}

/// Runs `m.<entry>` of `HEAD + body`, admitted alone, through a boundary over `engine` and `store`.
fn run(body: &str, entry: &str, engine: &mut Engine, store: &mut Store) -> Run {
    let source = format!("{HEAD}{body}");
    let (loaded, reads_state) = build(&source, entry);
    let producer = Producer {
        contract: contract(),
        checker: Some(checker()),
        author: Author::Own,
        module: sha256(source.as_bytes()),
        entry: entry.into(),
        profile: Profile::Research,
    };
    let pins = Pins { contracts: vec![contract()], checkers: vec![checker()] };
    let context = Context { run: entry.into(), base: "rev-1".into(), producer, reads_state, inputs: vec![], pins };
    let mut boundary = Boundary::new(engine, store, context);
    loaded.run("m", entry, vec![], &mut boundary, &Options::new(WIDE)).unwrap_or_else(|r| panic!("{r:?}"))
}

fn completed(run: &Run) -> &Value {
    assert_eq!(run.summary.outcome, Outcome::Completed, "{:?}", run.summary.stop);
    run.value.as_ref().expect("a value")
}

fn stopped(run: &Run, code: &str) {
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::Error, Some(code)), "{:?}", run.summary.stop);
}

fn nat() -> QTy {
    QTy { ty: Ty::Nat, display: false }
}

fn display_nat() -> QTy {
    QTy { ty: Ty::Nat, display: true }
}

/// FREEZE-01, workspace hit: the fixture's writer and reader admitted apart against one store. The store keeps the
/// writer's declared type, and the exact reader stops at the read with `LG2:type.exactness_violation`, before its
/// branch; the stored record and its block are untouched, and the engine is never asked.
#[test]
fn freeze_01_a_separate_exact_reader_of_a_stored_display_value_stops_at_the_read() {
    let (mut engine, mut store) = (Engine::default(), Store::default());
    let wrote = run(WRITER, "save", &mut engine, &mut store);
    completed(&wrote);
    let place = Place::Workspace("r".into());
    assert_eq!(store.types.get(&place), Some(&display_nat()));
    let before = store.records[&place].clone();
    let read = run(READER, "peek", &mut engine, &mut store);
    stopped(&read, EXACTNESS_VIOLATION);
    assert!(read.summary.stop.as_ref().is_some_and(|p| p.at.ends_with("#kernel")), "{:?}", read.summary.stop);
    assert!(engine.asked.is_empty(), "a workspace hit asks the engine nothing");
    assert!(equal(&store.records[&place].value, &before.value));
    assert_eq!(store.records[&place].block, before.block);
    // A reader of another base type stops with a type mismatch.
    stopped(&run(TEXT_READER, "peek", &mut engine, &mut store), TYPE_MISMATCH);
}

/// FREEZE-01, workspace hit, positive cases: a reader that keeps the display qualifier takes the value, and so does an
/// exact reader of an exact record; the value carries its stored block into what the run records (BND.32).
#[test]
fn freeze_01_a_reader_whose_type_keeps_the_stored_qualifier_takes_the_value() {
    let (mut engine, mut store) = (Engine::default(), Store::default());
    completed(&run(WRITER, "save", &mut engine, &mut store));
    let read = run(DISPLAY_READER, "peek", &mut engine, &mut store);
    assert!(equal(completed(&read), &Value::int(1)));

    let (mut engine, mut store) = (Engine::default(), Store::default());
    completed(&run(EXACT_WRITER, "save", &mut engine, &mut store));
    assert_eq!(store.types.get(&Place::Workspace("r".into())), Some(&nat()));
    assert!(equal(completed(&run(READER, "peek", &mut engine, &mut store)), &Value::int(10)));
    // Exact-to-display embedding is allowed at a read.
    assert!(equal(completed(&run(DISPLAY_READER, "peek", &mut engine, &mut store)), &Value::int(1)));
    assert!(engine.asked.is_empty());
}

/// FREEZE-01, engine fallback: the store holds no record `r`, so the read goes to the engine. A value the engine holds
/// under a display type stops the exact reader before the engine performs the read; one it holds as exact, or state
/// data, for which it declares nothing, is read, and the read records `read_state: yes`.
#[test]
fn freeze_01_the_engine_fallback_is_checked_against_the_type_the_engine_declares() {
    let mut store = Store::default();
    let mut engine = Engine::default();
    engine.held.insert("r".into(), (Value::int(1), Some(display_nat())));
    stopped(&run(READER, "peek", &mut engine, &mut store), EXACTNESS_VIOLATION);
    assert!(engine.asked.is_empty(), "the check precedes the engine's row");
    assert!(equal(completed(&run(DISPLAY_READER, "peek", &mut engine, &mut store)), &Value::int(1)));
    assert_eq!(engine.asked, ["r"]);

    for declared in [Some(nat()), None] {
        let mut engine = Engine::default();
        engine.held.insert("r".into(), (Value::int(1), declared));
        assert!(equal(completed(&run(READER, "peek", &mut engine, &mut store)), &Value::int(10)));
        assert_eq!(engine.asked, ["r"]);
    }
}

/// FREEZE-01, provenance on each path: a workspace hit joins the record's block and an engine fallback marks the run
/// as a state read, as before the check; a record written later in the same store carries both.
#[test]
fn freeze_01_provenance_on_each_path_is_unchanged() {
    const RELAY: &str = "export fn relay() -> Unit effects [snapshot, workspace] {\n    \
        return write_workspace<Nat>(\"out\", read_snapshot<Nat>(\"r\"));\n}\n";
    // Workspace hit: the written record cites the read record's block; the exact writer took in nothing.
    let (mut engine, mut store) = (Engine::default(), Store::default());
    completed(&run(EXACT_WRITER, "save", &mut engine, &mut store));
    let read_block = store.records[&Place::Workspace("r".into())].block.clone();
    completed(&run(RELAY, "relay", &mut engine, &mut store));
    let out = provenance::read(&store.records[&Place::Workspace("out".into())].block).expect("a block");
    assert_eq!(field::parts(&out), vec![sha256(&read_block)]);
    assert!(engine.asked.is_empty());
    // Engine fallback: the engine answers, and the written record reads state.
    let (mut engine, mut store) = (Engine::default(), Store::default());
    engine.held.insert("r".into(), (Value::int(1), None));
    completed(&run(RELAY, "relay", &mut engine, &mut store));
    let out = provenance::read(&store.records[&Place::Workspace("out".into())].block).expect("a block");
    assert!(field::may_read_state(&out));
    assert_eq!(engine.asked, ["r"]);
}

/// FREEZE-01: a later write of the record replaces its declared type with the value, both ways.
#[test]
fn freeze_01_an_overwrite_replaces_the_declared_type() {
    let (mut engine, mut store) = (Engine::default(), Store::default());
    completed(&run(WRITER, "save", &mut engine, &mut store));
    completed(&run(EXACT_WRITER, "save", &mut engine, &mut store));
    assert!(equal(completed(&run(READER, "peek", &mut engine, &mut store)), &Value::int(10)));
    completed(&run(WRITER, "save", &mut engine, &mut store));
    stopped(&run(READER, "peek", &mut engine, &mut store), EXACTNESS_VIOLATION);
}

/// Loads `HEAD + body` without the checker, which refuses a declared type in storage (`c600-check`'s
/// `stored_declared.rs`), to show the boundary refuses it too, and runs `m.<entry>` against `store`.
fn run_unchecked(body: &str, entry: &str, engine: &mut Engine, store: &mut Store) -> Run {
    let source = format!("{HEAD}{body}");
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty(), "{:#?}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|e| panic!("{e}"));
    let loaded = load(&lowered.program).unwrap_or_else(|r| panic!("{r:?}"));
    let producer = Producer {
        contract: contract(),
        checker: Some(checker()),
        author: Author::Own,
        module: sha256(source.as_bytes()),
        entry: entry.into(),
        profile: Profile::Research,
    };
    let pins = Pins { contracts: vec![contract()], checkers: vec![checker()] };
    let context =
        Context { run: entry.into(), base: "rev-1".into(), producer, reads_state: true, inputs: vec![], pins };
    let mut boundary = Boundary::new(engine, store, context);
    loaded.run("m", entry, vec![], &mut boundary, &Options::new(WIDE)).unwrap_or_else(|r| panic!("{r:?}"))
}

/// FREEZE-01, second round: two programs, each with a module `m` declaring `T` differently. A program cannot store a
/// declared sum value itself: it has no canonical form, so the writer stops at its write with
/// `PS1:input.noncanonical_value` and nothing is stored. A record a host keeps in the store under the writer's `T`
/// (here `a(Display<Nat>)`) is refused to a reader whose `T` holds a `Nat` or a `Text` with `LG2:type.mismatch`,
/// since the boundary sees neither declaration, and so is a generic reader's display slot.
#[test]
fn freeze_01_a_stored_declared_type_is_refused_at_the_read() {
    const WRITER_T: &str = "type T {\n    a(Display<Nat>);\n}\n\n\
        export fn save() -> Unit effects [workspace] {\n    \
        return write_workspace<T>(\"r\", a(display_if(approx_less(approx53(1), approx53(2)), 1, 2)));\n}\n";
    const NAT_READER: &str = "type T {\n    a(Nat);\n}\n\n\
        export fn peek() -> Nat effects [snapshot] {\n    \
        return match read_snapshot<T>(\"r\") {\n        a(n) => n;\n    };\n}\n";
    const TEXT_READER: &str = "type T {\n    a(Text);\n}\n\n\
        export fn peek() -> Text effects [snapshot] {\n    \
        return match read_snapshot<T>(\"r\") {\n        a(s) => s;\n    };\n}\n";
    let (mut engine, mut store) = (Engine::default(), Store::default());
    stopped(&run_unchecked(WRITER_T, "save", &mut engine, &mut store), NONCANONICAL_VALUE);
    assert!(store.records.is_empty() && store.types.is_empty());

    let place = Place::Workspace("r".into());
    let t = QTy { ty: Ty::Named { module: "m".into(), name: "T".into() }, display: false };
    let value = Value::sum(SumTy::Named { module: "m".into(), name: "T".into() }, "a", vec![Value::int(1)]);
    let stored = Stored { value, bytes: b"{}\n".to_vec(), block: Vec::new() };
    store.records.insert(place.clone(), stored);
    store.types.insert(place, t);
    stopped(&run_unchecked(NAT_READER, "peek", &mut engine, &mut store), TYPE_MISMATCH);
    stopped(&run_unchecked(TEXT_READER, "peek", &mut engine, &mut store), TYPE_MISMATCH);
    stopped(&run(DISPLAY_GENERIC, "peek", &mut engine, &mut store), TYPE_MISMATCH);
    assert!(engine.asked.is_empty());
}

/// FREEZE-01, second round, item 3: a stored approximation read under a display slot of an exact number stops with
/// `LG2:type.mismatch`; under its own approximate type it is read.
#[test]
fn freeze_01_a_stored_approximation_is_no_display_number() {
    const WRITER_A: &str = "export fn save() -> Unit effects [workspace] {\n    \
        return write_workspace<Approx<P53>>(\"r\", approx53(1));\n}\n";
    const DISPLAY_NAT: &str =
        "export fn peek() -> Display<Nat> effects [snapshot] {\n    return read_snapshot<Display<Nat>>(\"r\");\n}\n";
    const APPROX: &str =
        "export fn peek() -> Approx<P53> effects [snapshot] {\n    return read_snapshot<Approx<P53>>(\"r\");\n}\n";
    let (mut engine, mut store) = (Engine::default(), Store::default());
    completed(&run(WRITER_A, "save", &mut engine, &mut store));
    stopped(&run(DISPLAY_NAT, "peek", &mut engine, &mut store), TYPE_MISMATCH);
    completed(&run(APPROX, "peek", &mut engine, &mut store));
}
