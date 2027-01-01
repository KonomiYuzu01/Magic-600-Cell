//! Integration tests for mathematical names through the public interface of `CommandLayer` (K2, package N1):
//! - `object.copy` in both forms for every kind of object (Cell, Orbit, Piece, Position, Slot, Sticker), and the end of
//!   its answers with their revision and their epoch
//! - round trips of more than 2,000 objects over all 35 orbits and the fixed centres, with more slots of shared places
//! - 0.4 (`incidence-address-v1`) addresses accepted and answered in the present form, and refused in another edition;
//!   an address cut in its header
//! - `find_names`: neutral order, `FIND_LIMIT` and `beyond`
//! - every refusal that a layer over the genuine model can give, as `refused` and with its code and its typed reason,
//!   through `read_object` and, where the kind asked for plays no part, through `find_names`
//! - before and after each of these copies and queries, answered or refused, the same live state (its digest computed
//!   from the state itself), the same two histories with their redo steps, the same whole records and the same journal;
//!   also in Jumbling with pieces off the lattice. The two sweeps compare the live labels after each call and their
//!   digest at the end
//! - the tables of names: computed once and only when first needed, counted where they are computed, and their figures;
//!   made on another thread and taken once
//!
//! The tests of the limit, of the counts and of the figures make the same calls again and do not compare the layer
//! around each of them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::{
    code, digest, draft_args, object_copy_args, Caller, CanonicalObjectRef, CommandLayer, CompletionKind, CopyForm,
    Direction, Error, ExpectedKind, FindResult, HeadlessFrames, Invocation, JobOutput, MemoryStore, NameReadError,
    NameReason, Object, Overlay, Position, Provenance, Receipt, RecordValue, ResolvedObject, Secret, Shell, Status,
    Table, Transaction, WorkspaceRecord, DESK_UNDO_ROW, FIND_LIMIT, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, LAYOUT_UNDO_ROW,
    OBJECT_COPY_ROW, RECORD_ROW,
};
use c600_jumble::model::{CELL_SLOTS, NP, NS, POLES};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::codes::IDENTITY_MISMATCH;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet, ProtectionMode, ORBITS};
use c600_names::{Kind as NameKind, Names, OldAddressRefusal, Refusal as NameRefusal};

const SECRET: [u8; 32] = [11; 32];

/// The witness of position 1000, `@O30.C3.bad`, in a 0.4 address.
const OLD_WITNESS_1000: &str = "⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T";

const EVERY_KIND: [ExpectedKind; 6] = [
    ExpectedKind::Any,
    ExpectedKind::Cell,
    ExpectedKind::Orbit,
    ExpectedKind::Piece,
    ExpectedKind::Position,
    ExpectedKind::Slot,
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).expect("kernel loads"))).clone()
}

fn load_context() -> Context {
    Context::load(&repository().join("assets")).expect("exact model loads")
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(load_context())).clone()
}

/// The I_a menu of `research/jumbling/fixtures/wj-I_a.json`, the menu KN3's tests pin. At cap 0 item 0 is the identity,
/// items 1 to 11 are retained and 12 to 59 are jumble items.
fn pinned_menu() -> Menu {
    let path = repository().join("research/jumbling/fixtures/wj-I_a.json");
    let fixture = json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON");
    Menu::from_record(&ctx(), fixture.get("menu").expect("a menu")).expect("the pinned I_a menu")
}

/// The `address`es of `rust/c600-names/tests/old_addresses_04.json`, which 0.4's own code wrote, with their objects.
fn old_addresses() -> Vec<(Object, String)> {
    let path = repository().join("rust/c600-names/tests/old_addresses_04.json");
    let doc = json::parse(&std::fs::read(path).expect("0.4 fixture")).expect("valid JSON");
    let entries = doc.get("entries").and_then(Value::as_array).expect("entries array");
    let of = |entry: &Value| {
        let id = entry.get("id").and_then(Value::as_i64).unwrap() as usize;
        let object = match entry.get("kind").and_then(Value::as_str).unwrap() {
            "Piece" => Object::Piece(id),
            "Position" => Object::Position(id),
            "Slot" => Object::Slot(id),
            other => panic!("unexpected kind {other}"),
        };
        (object, entry.get("address").and_then(Value::as_str).unwrap().to_owned())
    };
    entries.iter().map(of).collect()
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

struct AcceptAllProvenance;

impl Provenance for AcceptAllProvenance {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

// ----- what no name query and no `object.copy` may change -----

/// The revision, the action order, both histories with the depth and the top of their undo and redo stacks, the
/// records whole (version, payload and provenance), the kept blocks, the journal, the protection and the working orbit.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    position: Position,
    records: BTreeMap<String, WorkspaceRecord>,
    blocks: BTreeMap<String, String>,
    journal: Vec<Transaction>,
    policy: ProtectionMode,
    protected: Vec<usize>,
    working_orbit: Option<usize>,
}

fn held(layer: &CommandLayer) -> Held {
    Held {
        position: layer.position(),
        records: layer.records().clone(),
        blocks: layer.blocks().clone(),
        journal: layer.store().log.clone(),
        policy: layer.policy(),
        protected: layer.protected().orbits().to_vec(),
        working_orbit: layer.working_orbit(),
    }
}

/// [`Held`] with the digests of the live state.
#[derive(Clone, Debug, PartialEq)]
struct LayerSnapshot {
    held: Held,
    labels: String,
    poses: Option<String>,
}

/// The digests are computed here from the live labels and the live poses. They are not the ones that the revision and the
/// retained state carry, which would still agree with each other if the state under them changed.
fn snapshot(layer: &CommandLayer) -> LayerSnapshot {
    let labels = layer.snapshot().labels().to_vec();
    let labels = kernel().state_from_labels(labels).expect("a permutation of the slots").digest().to_owned();
    let poses = layer.jumbled().map(|jumbled| jumbled.digest(&ctx()));
    assert_eq!(layer.revision().digest, *poses.as_ref().unwrap_or(&labels), "the revision names the live state");
    LayerSnapshot { held: held(layer), labels, poses }
}

/// Runs `call` and shows that it changed nothing.
fn unchanged<T>(layer: &mut CommandLayer, what: &str, call: impl FnOnce(&mut CommandLayer) -> T) -> T {
    let before = snapshot(layer);
    let answer = call(layer);
    assert_eq!(snapshot(layer), before, "{what} changed the layer");
    answer
}

/// [`CommandLayer::read_object`], shown to change nothing.
fn read(layer: &CommandLayer, text: &str, expected: ExpectedKind) -> Result<ResolvedObject, NameReadError> {
    let before = snapshot(layer);
    let answer = layer.read_object(text, expected);
    assert_eq!(snapshot(layer), before, "reading `{text}` as {expected:?} changed the layer");
    answer
}

/// [`CommandLayer::find_names`], shown to change nothing.
fn find(layer: &CommandLayer, text: &str) -> Result<FindResult, NameReadError> {
    let before = snapshot(layer);
    let answer = layer.find_names(text);
    assert_eq!(snapshot(layer), before, "finding `{text}` changed the layer");
    answer
}

/// What stands before a sweep of thousands of calls. After every call the labels themselves are compared, which is exact
/// and costs less than their digest.
struct Fixed {
    held: Held,
    labels: Vec<i32>,
}

impl Fixed {
    fn of(layer: &CommandLayer) -> Fixed {
        Fixed { held: held(layer), labels: layer.snapshot().labels().to_vec() }
    }

    fn check(&self, layer: &CommandLayer) {
        assert_eq!(held(layer), self.held);
        assert!(layer.snapshot().labels() == self.labels, "the live labels changed");
    }
}

// ----- layers -----

fn new_layer(with_context: bool) -> (CommandLayer, Shell) {
    let k = kernel();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08().with_drafts(),
        Secret::fixed(SECRET),
        MemoryStore::default(),
        "s-names",
        k.solved(),
        ProtectedSet::none(),
    );
    if with_context {
        layer.set_exact_context(ctx()).unwrap();
    }
    (layer, Shell::new(Secret::fixed(SECRET), "shell"))
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn commit_word(layer: &mut CommandLayer, shell: &mut Shell, frames: &mut HeadlessFrames, letter: i64) {
    let recipe = json::parse(format!(r#"[{{"kind":"word","moves":[{letter}]}}]"#).as_bytes()).unwrap();
    let preview = shell.invoke(layer, "operation.preview", draft_args(&recipe)).unwrap();
    let Status::Running(id) = preview.status else { panic!("preview failed: {:?}", preview.status) };
    layer.run_jobs();
    frames.present(shell, layer, id).unwrap();
    let execute = json::object([("preview", Value::Int(id as i64))]);
    assert!(committed(&shell.invoke(layer, "operation.execute", execute).unwrap()));
}

/// `workspace.set` of `record`: a new revision that leaves the puzzle as it is.
fn write_record(layer: &mut CommandLayer, shell: &mut Shell, record: &str) {
    let args = json::object([("record", text(record)), ("payload", text("hello")), ("provenance", text("{}"))]);
    assert!(matches!(shell.invoke(layer, RECORD_ROW, args).unwrap().status, Status::Completed(_)));
}

/// One step of the layout history: `keymap.name`, which [`populated_layer`] serves, writes `name`.
fn name_keymap(layer: &mut CommandLayer, shell: &mut Shell, name: &str) {
    let keymap = json::object([("digest", text(&"0".repeat(64))), ("revision", Value::Int(0))]);
    let args = json::object([("keymap", keymap), ("name", text(name))]);
    let receipt = shell.invoke(layer, "keymap.name", args).unwrap();
    assert!(matches!(receipt.status, Status::Running(_)), "layout row failed: {:?}", receipt.status);
    let job = layer.take_program_job().expect("layout program job").job;
    let value = RecordValue { payload: text(name), provenance: "{}".into() };
    let records = BTreeMap::from([("layout/keymap".to_owned(), value)]);
    let output = JobOutput { value: Value::Null, views: Vec::new(), records };
    let done = layer.finish_program_job_with(job, Ok(output)).unwrap();
    assert!(matches!(done.status, Status::Completed(_)));
}

fn undo(layer: &mut CommandLayer, shell: &mut Shell) {
    let hint = layer.undo_hint(Direction::Undo).expect("an action to undo").to_json();
    assert!(committed(&shell.invoke(layer, "session.undo", json::object([("hint", hint)])).unwrap()));
}

/// The desk's newest step goes back.
fn undo_on_the_desk(layer: &mut CommandLayer, shell: &mut Shell) {
    let hint = layer.desk_hint(Direction::Undo).expect("a step of the desk").to_json();
    assert!(committed(&shell.invoke(layer, DESK_UNDO_ROW, json::object([("hint", hint)])).unwrap()));
}

/// The solver switches to work on `orbit`.
fn work_on(layer: &mut CommandLayer, shell: &mut Shell, orbit: i64) {
    let receipt = shell.invoke(layer, "orbit.switch", json::object([("orbit", Value::Int(orbit))])).unwrap();
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
}

/// A layer off the solved state whose three histories all hold a step to undo and a step to redo, with three records.
fn populated_layer() -> (CommandLayer, Shell) {
    let (mut layer, mut shell) = new_layer(true);
    let mut frames = HeadlessFrames::new();
    layer.set_provenance(Box::new(AcceptAllProvenance));
    layer.serve_row("keymap.name", Overlay { module: "tools/layout".into(), entry: "name".into() }).unwrap();

    // The move history: a commit (generator 6 = C3(acb)), and a commit that is undone. The desk's: a record, and a
    // record that is undone.
    commit_word(&mut layer, &mut shell, &mut frames, 6);
    write_record(&mut layer, &mut shell, "note/test");
    write_record(&mut layer, &mut shell, "note/later");
    undo_on_the_desk(&mut layer, &mut shell);
    commit_word(&mut layer, &mut shell, &mut frames, 1);
    // The layout history: a step, and a step that is undone.
    name_keymap(&mut layer, &mut shell, "custom");
    name_keymap(&mut layer, &mut shell, "later");
    let hint = layer.layout_hint(Direction::Undo).expect("a layout step").to_json();
    assert!(committed(&shell.invoke(&mut layer, LAYOUT_UNDO_ROW, json::object([("hint", hint)])).unwrap()));
    undo(&mut layer, &mut shell);

    let at = layer.position();
    assert_eq!((at.moves.undo, at.moves.redo), (1, 1));
    assert_eq!((at.desk.undo, at.desk.redo), (1, 1));
    assert_eq!((at.layout.undo, at.layout.redo), (1, 1));
    assert!(at.moves.redo_target.is_some() && at.layout.redo_target.is_some());
    assert_eq!(layer.record("layout/keymap").map(|value| value.payload.clone()), Some(text("custom")));
    assert!(layer.records().contains_key("note/test"));
    assert_ne!(snapshot(&layer).labels, kernel().solved().digest(), "off the solved state");
    (layer, shell)
}

// ----- `object.copy` -----

/// `object.copy` by the shell, completed: its receipt, whose result digests the text that the layer answers for it.
fn copy(layer: &mut CommandLayer, shell: &mut Shell, object: &CanonicalObjectRef, form: CopyForm) -> Receipt {
    let receipt = shell.invoke(layer, OBJECT_COPY_ROW, object_copy_args(object, form)).unwrap();
    let Status::Completed(completion) = &receipt.status else {
        panic!("expected Completed for object.copy, got {:?}", receipt.status);
    };
    assert_eq!(completion.kind, CompletionKind::App);
    assert_eq!(completion.revision, *layer.revision());
    let result = completion.result.as_ref().expect("object.copy returns a ResultRef");
    assert_eq!(result.job, None);
    let answer = layer.copied_text(&receipt).expect("the copied text");
    assert_eq!(result.digest, digest(&text(answer)));
    receipt
}

/// [`copy`] in the typed form, shown to change nothing.
fn copy_typed(layer: &mut CommandLayer, shell: &mut Shell, object: Object) -> Receipt {
    let object = CanonicalObjectRef::of(object);
    unchanged(layer, "object.copy", |layer| copy(layer, shell, &object, CopyForm::Typed))
}

/// [`copy`]'s text, shown to change nothing.
fn copy_via_row(layer: &mut CommandLayer, shell: &mut Shell, object: CanonicalObjectRef, form: CopyForm) -> String {
    let receipt = unchanged(layer, "object.copy", |layer| copy(layer, shell, &object, form));
    layer.copied_text(&receipt).expect("the copied text").to_owned()
}

/// The error of a receipt that is `refused`. A `failed` one carries a code too and is not a refusal.
fn refusal(receipt: &Receipt) -> &Error {
    match &receipt.status {
        Status::Refused(error) => error,
        other => panic!("expected refused, got {other:?}"),
    }
}

/// The code with which `object.copy` refuses `args`, shown to change nothing.
fn invoke_refused(layer: &mut CommandLayer, shell: &mut Shell, args: Value) -> &'static str {
    let receipt =
        unchanged(layer, "a refused object.copy", |layer| shell.invoke(layer, OBJECT_COPY_ROW, args).unwrap());
    refusal(&receipt).code
}

#[test]
fn object_copy_both_forms_for_every_kind_and_invariance() {
    let (mut layer, mut shell) = populated_layer();
    let model = layer.revision().identity.clone();
    let before_all = snapshot(&layer);

    let cases: &[(Object, String, &str)] = &[
        (Object::Cell(13), "C14".to_owned(), "C14"),
        (Object::Orbit(30), "O30".to_owned(), "O30"),
        (Object::Piece(1000), format!("Magic600.Piece|corner-letters-v1|{model}|O30.C3.bad"), "piece 1000"),
        (Object::Position(1000), format!("Magic600.Position|corner-letters-v1|{model}|@O30.C3.bad"), "position 1000"),
        (Object::Slot(8577), format!("Magic600.Slot|corner-letters-v1|{model}|@O30.C3.bad:C20"), "slot 8577"),
        (Object::Sticker(8577), "O30.C3.bad:C20".to_owned(), "sticker 8577"),
        // Fixed cell centres too
        (Object::Piece(4670), format!("Magic600.Piece|corner-letters-v1|{model}|C14.0"), "piece 4670"),
        (Object::Position(4670), format!("Magic600.Position|corner-letters-v1|{model}|@C14.0"), "position 4670"),
        (Object::Slot(5629), format!("Magic600.Slot|corner-letters-v1|{model}|@C14.0:C14"), "slot 5629"),
        (Object::Sticker(5629), "C14.0:C14".to_owned(), "sticker 5629"),
    ];

    for (object, expected_typed, expected_canon) in cases {
        // Without explicit model pin
        let typed = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(*object), CopyForm::Typed);
        let canon = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(*object), CopyForm::Canonical);
        assert_eq!(typed, *expected_typed, "typed form for {object:?}");
        assert_eq!(canon, *expected_canon, "canonical form for {object:?}");

        // With explicit matching model pin
        let pinned = CanonicalObjectRef::for_model(*object, &model);
        let typed_pinned = copy_via_row(&mut layer, &mut shell, pinned, CopyForm::Typed);
        assert_eq!(typed_pinned, *expected_typed, "pinned typed form for {object:?}");
    }

    // Retry idempotency & command-ID reuse refusal
    let args1 = object_copy_args(&CanonicalObjectRef::of(Object::Piece(1000)), CopyForm::Typed);
    let args2 = object_copy_args(&CanonicalObjectRef::of(Object::Piece(1001)), CopyForm::Typed);
    let inv = shell.prepare(&layer, OBJECT_COPY_ROW, args1).unwrap();
    let r1 = unchanged(&mut layer, "a copy", |layer| shell.send(layer, inv.clone()));
    let r2 = unchanged(&mut layer, "its retry", |layer| shell.send(layer, inv.clone()));
    assert_eq!(r1, r2);
    let reused = Invocation { args: args2, ..inv };
    let r3 = unchanged(&mut layer, "a reused command ID", |layer| shell.send(layer, reused));
    assert_eq!(refusal(&r3).code, code::COMMAND_ID_REUSED);

    assert_eq!(snapshot(&layer), before_all);
}

/// N1B-01: an answer of `object.copy` belongs to the revision it was read at. Any new revision ends it, a workspace
/// write's too; the command's receipt stays as it was (LI.29). A new copy, also of the same object in the same form,
/// answers for its own receipt alone.
#[test]
fn a_copied_answer_ends_with_its_revision() {
    let (mut layer, mut shell) = populated_layer();
    let first = copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    let cell = copy_typed(&mut layer, &mut shell, Object::Cell(13));
    let answer = layer.copied_text(&first).expect("the revision stands").to_owned();
    assert_eq!(layer.copied_text(&cell), Some("C14"), "answers of one revision stand together");

    let at = layer.revision().clone();
    write_record(&mut layer, &mut shell, "note/later");
    assert_ne!(*layer.revision(), at);
    assert_eq!(layer.copied_text(&first), None, "the answer outlives its revision");
    assert_eq!(layer.copied_text(&cell), None);
    assert_eq!(layer.outcome(&first.command, &first.request).as_ref(), Some(&first), "the receipt stays");

    let second = copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    assert_eq!(layer.copied_text(&second), Some(answer.as_str()));
    assert_eq!(layer.copied_text(&first), None, "an identical copy brings the first answer back");
    assert_eq!(layer.copied_text(&cell), None);

    // An undo makes a new revision too, although it goes back to an earlier head.
    undo(&mut layer, &mut shell);
    let third = copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    assert_eq!(layer.copied_text(&third), Some(answer.as_str()));
    assert_eq!([layer.copied_text(&first), layer.copied_text(&second)], [None, None]);
}

/// N1B-01: a restart ends the epoch, and with it every answer of `object.copy`; its command then answers
/// `unknown_outcome` (CT-ONE-21). The tables of names stay. A layer opened from the same store holds no answer either.
#[test]
fn a_restart_ends_every_copied_answer_and_keeps_the_tables() {
    let (mut layer, mut shell) = new_layer(true);
    let first = copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    let cell = copy_typed(&mut layer, &mut shell, Object::Cell(13));
    assert!(layer.copied_text(&first).is_some() && layer.copied_text(&cell).is_some());

    layer.restart(Secret::fixed([12; 32]));
    let lost = layer.outcome(&first.command, &first.request).expect("the command is known");
    assert_eq!(lost.status, Status::UnknownOutcome);
    assert_eq!(layer.copied_text(&first), None, "the answer outlives its epoch");
    assert_eq!(layer.copied_text(&cell), None);

    let again = copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    assert!(layer.copied_text(&again).is_some());
    assert_eq!(layer.copied_text(&first), None, "an identical copy brings the first answer back");
    assert_eq!([layer.copied_text(&lost), layer.copied_text(&cell)], [None, None]);
    assert_eq!(layer.names_table_builds(), (1, 0), "the tables of names stay");
    let store = layer.store().clone();
    let opened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(opened.copied_text(&again), None);
}

/// N1B-04: `object.copy`'s availability for its arguments reads the reference as the invocation does, with the same
/// codes, and builds no table of names.
#[test]
fn availability_reads_the_reference_as_the_invocation_does() {
    let (mut layer, mut shell) = new_layer(true);
    let typed = |object: Value| json::object([("object", object), ("form", text("typed"))]);
    let reference = |object: &str| typed(json::parse(object.as_bytes()).unwrap());
    let cell = r#"{"kind": "cell", "id": 0}"#;
    let cases = [
        (json::object([]), code::ARGUMENT_FORM),
        (json::object([("object", json::parse(cell.as_bytes()).unwrap())]), code::ARGUMENT_FORM),
        (json::object([("form", text("typed"))]), code::ARGUMENT_FORM),
        (
            json::object([("object", json::parse(cell.as_bytes()).unwrap()), ("form", text("display"))]),
            code::ARGUMENT_FORM,
        ),
        (typed(text("C1")), code::ARGUMENT_FORM),
        (typed(Value::Null), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "vertex", "id": 0}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": 1, "id": 0}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "cell", "id": "0"}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "cell"}"#), code::ARGUMENT_FORM),
        (reference(r#"{"id": 0}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "cell", "id": 0, "extra": 1}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "cell", "id": 0, "model": ""}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "cell", "id": 0, "model": 1}"#), code::ARGUMENT_FORM),
        (reference(r#"{"kind": "piece", "id": -1}"#), code::NAMED_OBJECT_INVALID),
    ];
    for (args, expected) in cases {
        let shown = args.canonical();
        let answer = layer.availability_for(OBJECT_COPY_ROW, &args).map_err(|error| error.code);
        assert_eq!(invoke_refused(&mut layer, &mut shell, args), expected, "invocation of {shown}");
        assert_eq!(answer, Err(expected), "availability of {shown}");
    }
    assert_eq!(layer.availability_for(OBJECT_COPY_ROW, &reference(cell)), Ok(()));
    let whole = CanonicalObjectRef::for_model(Object::Slot(8577), layer.revision().identity.clone());
    let whole = object_copy_args(&whole, CopyForm::Canonical);
    assert_eq!(layer.availability_for(OBJECT_COPY_ROW, &whole), Ok(()));
    assert_eq!(layer.names_table_builds(), (0, 0), "none of these answers needs a table");
}

// ----- reading back and Find -----

#[test]
fn round_trip_over_2000_objects_spread_across_all_orbits() {
    let (mut layer, mut shell) = populated_layer();
    let exact = ctx();
    let model = &exact.model;
    let start = snapshot(&layer);
    let fixed = Fixed::of(&layer);

    // Copies the object, reads its address and its full name back and finds it; every call leaves the layer as it was.
    let mut round_trip = |object: Object, kind: ExpectedKind| {
        let receipt = copy(&mut layer, &mut shell, &CanonicalObjectRef::of(object), CopyForm::Typed);
        fixed.check(&layer);
        let address = layer.copied_text(&receipt).expect("the copied text").to_owned();
        let read = layer.read_object(&address, kind).unwrap();
        fixed.check(&layer);
        assert_eq!((read.object, &read.address, read.from_old_edition), (object, &address, false));
        let typed = layer.read_object(&read.typed, kind);
        fixed.check(&layer);
        assert_eq!(typed.as_ref(), Ok(&read));
        let found = layer.find_names(&address);
        fixed.check(&layer);
        assert_eq!(found, Ok(FindResult { matches: vec![read], limit: FIND_LIMIT, beyond: 0 }));
    };
    let mut total = 0usize;

    // 1. 60 cells (spread across 0..600)
    for cell in (0..POLES).step_by(10) {
        round_trip(Object::Cell(cell), ExpectedKind::Cell);
        total += 1;
    }

    // 2. All 35 orbits
    for orbit in 0..ORBITS {
        round_trip(Object::Orbit(orbit), ExpectedKind::Orbit);
        total += 1;
    }

    // 3. 25 pieces from EVERY moving orbit (35 * 25 = 875 pieces) plus 25 fixed centres = 900 places. For each place,
    // Piece, Position AND the slot on its first cell -> 900 * 3 = 2,700 objects.
    let mut by_orbit: Vec<Vec<usize>> = vec![Vec::new(); ORBITS + 1]; // index 35 = centres
    for id in 0..NP {
        let bucket = usize::try_from(model.orbit_id[id]).unwrap_or(ORBITS);
        if by_orbit[bucket].len() < 25 {
            by_orbit[bucket].push(id);
        }
    }
    let slot_on = |cell: u16, id: usize| {
        let cell = usize::from(cell);
        (cell * CELL_SLOTS..(cell + 1) * CELL_SLOTS).find(|&s| model.slot_piece[s] as usize == id).unwrap()
    };
    let mut more = 0usize;
    for (bucket, ids) in by_orbit.iter().enumerate() {
        assert_eq!(ids.len(), 25, "orbit bucket {bucket} should have at least 25 pieces");
        for (at, &id) in ids.iter().enumerate() {
            round_trip(Object::Piece(id), ExpectedKind::Piece);
            round_trip(Object::Position(id), ExpectedKind::Position);
            let hosts = model.hosts(id);
            round_trip(Object::Slot(slot_on(hosts[0], id)), ExpectedKind::Slot);
            total += 3;
            // 4. More slots of the places on several cells: every one of the bucket's first place, the last one of the
            // others.
            let others = if at == 0 { &hosts[1..] } else { &hosts[1.max(hosts.len() - 1)..] };
            for &cell in others {
                round_trip(Object::Slot(slot_on(cell, id)), ExpectedKind::Slot);
                more += 1;
            }
        }
    }

    assert_eq!(total, 2_795, "the sweep of one object of each kind for each place");
    let shared = by_orbit.iter().filter(|ids| model.hosts(ids[0]).len() > 1).count();
    assert!(shared > 0 && more >= 25 * shared, "{more} more slots for {shared} orbits with shared places");
    assert_eq!(snapshot(&layer), start);
}

#[test]
fn working_orbit_controls_short_forms_only() {
    let (mut layer, mut shell) = populated_layer();
    let no_orbit = NameReason::Name(NameRefusal::NoWorkingOrbit);

    // Without a working orbit, short forms are refused and never guessed.
    assert_eq!(layer.working_orbit(), None);
    for (short, kind) in
        [("C3.bad", ExpectedKind::Piece), ("@C3.bad", ExpectedKind::Position), ("@C3.bad:C20", ExpectedKind::Slot)]
    {
        let refused = read(&layer, short, kind).unwrap_err();
        assert_eq!((refused.error.code, &refused.reason), (code::NAMED_OBJECT_INVALID, &no_orbit));
        assert_eq!(find(&layer, short), Err(refused));
    }

    // Setting working orbit to O30 resolves C3.bad to piece 1000.
    work_on(&mut layer, &mut shell, 30);
    assert_eq!(layer.working_orbit(), Some(30));
    let r30 = read(&layer, "C3.bad", ExpectedKind::Piece).unwrap();
    assert_eq!(r30.object, Object::Piece(1000));
    assert_eq!(r30.typed, "O30.C3.bad");
    assert_eq!(read(&layer, "@C3.bad", ExpectedKind::Position).unwrap().object, Object::Position(1000));
    assert_eq!(read(&layer, "@C3.bad:C20", ExpectedKind::Slot).unwrap().object, Object::Slot(8577));
    assert_eq!(find(&layer, "C3.bad").unwrap().matches[0].object, Object::Piece(1000));

    // Changing the working orbit to O05 resolves the same short forms to piece and position 932 and to its slot on C3,
    // while full names stay unchanged.
    work_on(&mut layer, &mut shell, 5);
    let model = &ctx().model;
    let slot = (2 * CELL_SLOTS..3 * CELL_SLOTS).find(|&slot| model.slot_piece[slot] == 932).unwrap();
    for (short, kind, object, full) in [
        ("C3.bad", ExpectedKind::Piece, Object::Piece(932), "O05.C3.bad"),
        ("@C3.bad", ExpectedKind::Position, Object::Position(932), "@O05.C3.bad"),
        ("@C3.bad:C3", ExpectedKind::Slot, Object::Slot(slot), "@O05.C3.bad:C3"),
    ] {
        let read = read(&layer, short, kind).unwrap();
        assert_eq!((read.object, read.typed.as_str()), (object, full));
        assert_eq!(find(&layer, short).unwrap().matches, vec![read]);
    }
    let elsewhere = read(&layer, "@C3.bad:C20", ExpectedKind::Slot).unwrap_err();
    assert_eq!(elsewhere.reason, NameReason::Name(NameRefusal::NotOnCell(19)), "O05's place has one slot");
    assert_eq!(read(&layer, "O30.C3.bad", ExpectedKind::Piece).unwrap().object, Object::Piece(1000));
    assert_eq!(read(&layer, "@O30.C3.bad", ExpectedKind::Position).unwrap().object, Object::Position(1000));

    // A copied address missing its orbit is still refused even when a working orbit is set!
    let bad_addr = format!("Magic600.Piece|corner-letters-v1|{}|C3.bad", layer.revision().identity);
    assert_eq!(read(&layer, &bad_addr, ExpectedKind::Piece).unwrap_err().reason, no_orbit);
    assert_eq!(find(&layer, &bad_addr).unwrap_err().reason, no_orbit);

    // Without the two switches, short forms are refused again.
    undo_on_the_desk(&mut layer, &mut shell);
    assert_eq!(layer.working_orbit(), Some(30));
    undo_on_the_desk(&mut layer, &mut shell);
    assert_eq!(read(&layer, "C3.bad", ExpectedKind::Piece).unwrap_err().reason, no_orbit);

    // Out-of-range working orbit is refused.
    let far = json::object([("orbit", Value::Int(ORBITS as i64))]);
    let refused = unchanged(&mut layer, "a refused working orbit", |layer| shell.invoke(layer, "orbit.switch", far));
    assert_eq!(refusal(&refused.unwrap()).code, code::NAMED_OBJECT_INVALID);
}

#[test]
fn old_04_addresses_accepted_and_answered_in_present_form() {
    let (layer, _shell) = populated_layer();
    let start = snapshot(&layer);
    let fixed = Fixed::of(&layer);
    let read = |text: &str, kind: ExpectedKind| {
        let answer = layer.read_object(text, kind);
        fixed.check(&layer);
        answer
    };
    let entries = old_addresses();
    assert!(entries.len() >= 100);

    for (object, addr_04) in &entries {
        let (expected_kind, wrong_kind) = match object {
            Object::Piece(_) => (ExpectedKind::Piece, ExpectedKind::Position),
            Object::Position(_) => (ExpectedKind::Position, ExpectedKind::Piece),
            _ => (ExpectedKind::Slot, ExpectedKind::Position),
        };

        // Specific kind
        let resolved = read(addr_04, expected_kind).unwrap();
        assert_eq!(resolved.object, *object);
        assert!(resolved.from_old_edition);
        assert!(resolved.address.contains("|corner-letters-v1|"), "in the present form: {}", resolved.address);
        // Any kind & Find
        assert_eq!(read(addr_04, ExpectedKind::Any).unwrap(), resolved);
        let found = layer.find_names(addr_04).unwrap();
        fixed.check(&layer);
        assert_eq!(found, FindResult { matches: vec![resolved.clone()], limit: FIND_LIMIT, beyond: 0 });
        // The answered 1.0 address reads back to the same object and says that it is of this edition.
        let round = read(&resolved.address, expected_kind).unwrap();
        assert_eq!(round, ResolvedObject { from_old_edition: false, ..resolved });
        // Wrong kind refuses the 0.4 address
        let wrong = read(addr_04, wrong_kind).unwrap_err();
        assert_eq!(wrong.error.code, code::NAMED_OBJECT_INVALID);
        assert!(matches!(wrong.reason, NameReason::Name(NameRefusal::WrongKind { .. })));
    }

    // 0.4 address into Cell/Orbit reader is refused
    let sample_04 = &entries[0].1;
    assert_eq!(read(sample_04, ExpectedKind::Cell).unwrap_err().reason, NameReason::Name(NameRefusal::NotACell));
    assert_eq!(read(sample_04, ExpectedKind::Orbit).unwrap_err().reason, NameReason::Name(NameRefusal::NotAnOrbit));

    assert_eq!(snapshot(&layer), start);
}

/// N1B-02: the header of an address is read before the rules for its payload. A genuine 0.4 address whose edition alone
/// is changed names another edition, for every kind that a caller can ask for, and so does a cut one. No witness is
/// tried for it: the tables of 0.4 addresses are not computed.
#[test]
fn a_04_address_of_another_edition_is_an_identity_mismatch() {
    let (layer, _shell) = new_layer(true);
    let entries = old_addresses();
    let genuine: Vec<&String> = [
        entries.iter().find(|(object, _)| matches!(object, Object::Piece(_))),
        entries.iter().find(|(object, _)| matches!(object, Object::Position(_))),
        entries.iter().find(|(object, _)| matches!(object, Object::Slot(_))),
    ]
    .into_iter()
    .map(|entry| &entry.expect("an address of each kind").1)
    .collect();
    let mut texts: Vec<String> = genuine.iter().map(|text| (*text).clone()).collect();
    assert!(texts.iter().all(|text| !text.is_ascii()), "0.4 writes its witnesses in other letters");
    // Without its region word, and without its model.
    texts.push(genuine[0].rsplit_once(" / ").unwrap().0.to_owned());
    texts.push(genuine[0].replace(&format!("|{}", layer.revision().identity), ""));
    assert_eq!(texts[4].split('|').count(), 3);

    for text in &texts {
        for edition in ["incidence-address-v2", "incidence-address-v0", "corner-letters-v2"] {
            let changed = text.replace("incidence-address-v1", edition);
            let expected = NameReadError {
                error: Error::new(IDENTITY_MISMATCH, format!("another naming edition: {edition}")),
                reason: NameReason::Name(NameRefusal::OtherEdition(edition.to_owned())),
            };
            for kind in EVERY_KIND {
                assert_eq!(read(&layer, &changed, kind), Err(expected.clone()), "{kind:?}: {changed}");
            }
            assert_eq!(find(&layer, &changed), Err(expected), "Find: {changed}");
        }
    }
    assert_eq!(layer.names_table_builds(), (1, 0), "no witness was tried");
    for text in genuine {
        assert!(read(&layer, text, ExpectedKind::Any).is_ok());
    }
    assert_eq!(layer.names_table_builds(), (1, 1));
}

/// N1B-08: a text that ends before the `|` after its edition has no edition to disagree with: it is an address with
/// missing parts, in either edition, through both queries. With that `|` the edition is read as it stands.
#[test]
fn a_header_without_its_last_delimiter_is_an_address_with_missing_parts() {
    let (layer, _shell) = new_layer(true);
    let parts = NameReason::Name(NameRefusal::AddressParts);
    let old_parts = NameReason::OldAddress(OldAddressRefusal::AddressParts);
    for (text, reason) in [
        ("Magic600.Piece|corner-lett", &parts),
        ("Magic600.Piece|corner-letters-v1", &parts),
        ("Magic600.Piece|", &parts),
        ("Magic600.Position|incidence-addr", &parts),
        ("Magic600.Position|incidence-address-v1", &old_parts),
    ] {
        for answer in [read(&layer, text, ExpectedKind::Any).map(|_| ()), find(&layer, text).map(|_| ())] {
            let refused = answer.unwrap_err();
            assert_eq!((refused.error.code, &refused.reason), (code::ARGUMENT_FORM, reason), "`{text}`");
        }
    }
    for edition in ["corner-lett", "incidence-addr", ""] {
        let text = format!("Magic600.Piece|{edition}|");
        for answer in [read(&layer, &text, ExpectedKind::Any).map(|_| ()), find(&layer, &text).map(|_| ())] {
            let refused = answer.unwrap_err();
            let other = NameReason::Name(NameRefusal::OtherEdition(edition.to_owned()));
            assert_eq!((refused.error.code, refused.reason), (IDENTITY_MISMATCH, other), "`{text}`");
        }
    }
    assert_eq!(layer.names_table_builds(), (1, 0), "no witness was tried");
}

// ----- refusals -----

#[test]
fn every_refusal_of_object_copy() {
    // Without exact model context: row_not_built, and tables are NOT built.
    let (mut bare, mut bare_shell) = new_layer(false);
    let cell = object_copy_args(&CanonicalObjectRef::of(Object::Cell(0)), CopyForm::Typed);
    assert_eq!(bare.availability(OBJECT_COPY_ROW).unwrap_err().code, code::ROW_NOT_BUILT);
    assert_eq!(bare.availability_for(OBJECT_COPY_ROW, &cell).unwrap_err().code, code::ROW_NOT_BUILT);
    assert_eq!(invoke_refused(&mut bare, &mut bare_shell, cell.clone()), code::ROW_NOT_BUILT);
    assert!(!bare.names_ready());

    let (mut layer, mut shell) = populated_layer();
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    assert!(layer.availability_for(OBJECT_COPY_ROW, &cell).is_ok());

    // Unexpected argument blocks (inputs) on object.copy are refused with ARGUMENT_FORM
    let with_inputs = shell.prepare(&layer, OBJECT_COPY_ROW, cell.clone()).unwrap();
    let receipt = unchanged(&mut layer, "a copy with blocks", |layer| {
        layer.invoke_with_inputs(&Caller::Shell, with_inputs, vec![b"{}".to_vec()])
    });
    assert_eq!(refusal(&receipt).code, code::ARGUMENT_FORM);

    // Runtime caller is refused object.copy (Kind::App, KN5.15)
    let epoch = layer.revision().epoch;
    let envelope = |command: &str, epoch: u64| Invocation {
        command: command.into(),
        row: OBJECT_COPY_ROW.into(),
        args: cell.clone(),
        token: None,
        epoch,
        budget: None,
    };
    let run = Caller::Runtime { run: "run1".into() };
    let receipt = unchanged(&mut layer, "a run's copy", |layer| layer.invoke(&run, envelope("run1/1", epoch)));
    assert_eq!(refusal(&receipt).code, code::COMMIT_ROW_REFUSED);

    // Wrong epoch
    let late = envelope("shell/bad-epoch", epoch + 99);
    let receipt = unchanged(&mut layer, "a copy of another epoch", |layer| layer.invoke(&Caller::Shell, late));
    assert_eq!(refusal(&receipt).code, code::EPOCH_CHANGED);

    // A malformed reference: every form is in `availability_reads_the_reference_as_the_invocation_does`.
    let malformed = json::object([("object", text("C1")), ("form", text("typed"))]);
    assert_eq!(invoke_refused(&mut layer, &mut shell, malformed), code::ARGUMENT_FORM);

    // Object of another model
    let other = CanonicalObjectRef::for_model(Object::Piece(1000), "0".repeat(64));
    let other = object_copy_args(&other, CopyForm::Typed);
    assert_eq!(invoke_refused(&mut layer, &mut shell, other), IDENTITY_MISMATCH);

    // Nonexistent objects (out-of-range id for every kind)
    for bad_obj in [
        Object::Cell(POLES),
        Object::Orbit(ORBITS),
        Object::Piece(NP),
        Object::Position(NP),
        Object::Slot(NS),
        Object::Sticker(NS),
    ] {
        for form in [CopyForm::Typed, CopyForm::Canonical] {
            let args = object_copy_args(&CanonicalObjectRef::of(bad_obj), form);
            assert_eq!(invoke_refused(&mut layer, &mut shell, args), code::NAMED_OBJECT_INVALID, "{bad_obj:?}");
        }
    }
}

/// Every refusal of a text that does not depend on the kind asked for, through both queries, which give the same one.
/// Not run: `Model` and `Table`, which no layer over the genuine model gives, and the refusals of the 0.4 reader for an
/// empty text and another edition, which the layer never sends to it.
#[test]
fn every_refusal_of_a_text_through_read_and_find() {
    let not_ready = |refused: NameReadError| {
        assert_eq!((refused.error.code, refused.reason), (code::ROW_NOT_BUILT, NameReason::NotReady));
    };
    let (bare, _) = new_layer(false);
    not_ready(read(&bare, "C1", ExpectedKind::Cell).unwrap_err());
    not_ready(read(&bare, "C1", ExpectedKind::Any).unwrap_err());
    not_ready(find(&bare, "C1").unwrap_err());
    assert!(!bare.names_ready());

    let (mut layer, mut shell) = populated_layer();
    work_on(&mut layer, &mut shell, 30);
    let model = layer.revision().identity.clone();
    let other = "0".repeat(64);
    let new = |kind: &str, model: &str, name: &str| format!("Magic600.{kind}|corner-letters-v1|{model}|{name}");
    let old = |model: &str, witness: &str| format!("Magic600.Position|incidence-address-v1|{model}|{witness}");
    assert_eq!(read(&layer, &old(&model, OLD_WITNESS_1000), ExpectedKind::Any).unwrap().object, Object::Position(1000));

    use NameRefusal as New;
    use OldAddressRefusal as Old;
    let (form, object) = (code::ARGUMENT_FORM, code::NAMED_OBJECT_INVALID);
    let names = [
        (String::new(), form, New::Empty),
        (" \t ".to_owned(), form, New::Empty),
        ("A".repeat(300), form, New::TooLong),
        ("С3".to_owned(), form, New::NotPlain),
        ("C013".to_owned(), object, New::CellZero),
        ("C601".to_owned(), object, New::CellRange),
        ("O35".to_owned(), object, New::NotAnOrbit),
        ("@C3".to_owned(), object, New::CellAlone),
        ("O30.C14.0".to_owned(), object, New::CentreWithOrbit),
        ("C3.aaa".to_owned(), object, New::CornerTwice),
        ("C3.ba".to_owned(), object, New::LetterCount { orbit: 30, letters: 3 }),
        ("O04.C3.bad".to_owned(), object, New::NoSuchOrder { orbit: 4, twin: true }),
        ("@C3.bad:C4".to_owned(), object, New::NotOnCell(3)),
        ("C3.bad:C20".to_owned(), object, New::Sticker),
        ("C3(acb)".to_owned(), form, New::NotAName),
        ("[5, 6]".to_owned(), form, New::NotAName),
        ("Magic600.Piece|corner-letters-v1|only-three".to_owned(), form, New::AddressParts),
        ("Magic600.Vertex|corner-letters-v1|m|x".to_owned(), form, New::AddressKind),
        (
            format!("Magic600.Piece|corner-letters-v2|{model}|O30.C3.bad"),
            IDENTITY_MISMATCH,
            New::OtherEdition("corner-letters-v2".to_owned()),
        ),
        (new("Piece", &other, "O30.C3.bad"), IDENTITY_MISMATCH, New::OtherModel),
        (
            new("Piece", &model, "@O30.C3.bad"),
            form,
            New::AddressDisagrees { says: NameKind::Piece, name: NameKind::Position },
        ),
        (new("Piece", &model, "O30.C20.cad"), form, New::AddressNotExact),
        (new("Piece", &model, "C3.bad"), object, New::NoWorkingOrbit),
    ];
    let old_names = [
        (old(&other, OLD_WITNESS_1000), IDENTITY_MISMATCH, Old::OtherModel),
        (format!("Magic600.Position|incidence-address-v1|{model}"), form, Old::AddressParts),
        (old(&model, OLD_WITNESS_1000).replace("Position", "Vertex"), form, Old::AddressKind),
        (old(&model, &OLD_WITNESS_1000.repeat(5)), form, Old::TooLong),
        (old(&model, "bad\nline"), form, Old::ControlChar),
        (old(&model, "only-two / parts"), form, Old::WitnessParts),
        (old(&model, "⟨9,9,9,9⟩ / 2S·16C·1 / u1: T⁻¹ H T"), object, Old::UnknownPole),
        (old(&model, "⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / nonsense"), object, Old::UnknownWitness),
    ];
    let names = names.into_iter().map(|(text, code, why)| (text, code, why.to_string(), NameReason::Name(why)));
    let old_names =
        old_names.into_iter().map(|(text, code, why)| (text, code, why.to_string(), NameReason::OldAddress(why)));
    for (text, code, detail, reason) in names.chain(old_names) {
        let expected = NameReadError { error: Error::new(code, detail), reason };
        assert_eq!(read(&layer, &text, ExpectedKind::Any), Err(expected.clone()), "reading `{text}`");
        assert_eq!(find(&layer, &text), Err(expected), "finding `{text}`");
    }
}

/// The refusals that depend on the kind asked for. Find asks for none, so there each text has its own answer.
#[test]
fn every_refusal_of_a_wrong_kind() {
    let (mut layer, mut shell) = populated_layer();
    work_on(&mut layer, &mut shell, 30);
    let wrong = |wanted, found| NameRefusal::WrongKind { wanted, found };
    let old = format!("Magic600.Position|incidence-address-v1|{}|{OLD_WITNESS_1000}", layer.revision().identity);
    for (text, kind, reason, found) in [
        ("O30", ExpectedKind::Cell, NameRefusal::NotACell, Object::Orbit(30)),
        ("C3.bad", ExpectedKind::Cell, NameRefusal::NotACell, Object::Piece(1000)),
        (&old, ExpectedKind::Cell, NameRefusal::NotACell, Object::Position(1000)),
        ("C14", ExpectedKind::Orbit, NameRefusal::NotAnOrbit, Object::Cell(13)),
        (&old, ExpectedKind::Orbit, NameRefusal::NotAnOrbit, Object::Position(1000)),
        ("C3", ExpectedKind::Piece, NameRefusal::CellAlone, Object::Cell(2)),
        ("C3", ExpectedKind::Slot, NameRefusal::CellAlone, Object::Cell(2)),
        ("@C3.bad", ExpectedKind::Piece, wrong(NameKind::Piece, NameKind::Position), Object::Position(1000)),
        ("C3.bad", ExpectedKind::Position, wrong(NameKind::Position, NameKind::Piece), Object::Piece(1000)),
        ("@C3.bad:C20", ExpectedKind::Position, wrong(NameKind::Position, NameKind::Slot), Object::Slot(8577)),
        ("@C3.bad", ExpectedKind::Slot, wrong(NameKind::Slot, NameKind::Position), Object::Position(1000)),
        (&old, ExpectedKind::Piece, wrong(NameKind::Piece, NameKind::Position), Object::Position(1000)),
        (&old, ExpectedKind::Slot, wrong(NameKind::Slot, NameKind::Position), Object::Position(1000)),
    ] {
        let error = Error::new(code::NAMED_OBJECT_INVALID, reason.to_string());
        let expected = NameReadError { error, reason: NameReason::Name(reason) };
        assert_eq!(read(&layer, text, kind), Err(expected), "`{text}` as {kind:?}");
        assert_eq!(find(&layer, text).unwrap().matches[0].object, found, "finding `{text}`");
    }
}

/// `set_exact_context` refuses a context of another model and keeps the one it has, or none.
#[test]
fn a_context_of_another_model_is_refused_and_the_names_stay() {
    let mut other = load_context();
    other.model.model_id = "0".repeat(64);
    let other = Arc::new(other);
    let refused = |layer: &mut CommandLayer| {
        let answer = unchanged(layer, "a refused context", |layer| layer.set_exact_context(other.clone()));
        assert_eq!(answer.unwrap_err().code, IDENTITY_MISMATCH);
    };

    let (mut bare, _) = new_layer(false);
    refused(&mut bare);
    assert_eq!(find(&bare, "O30.C3.bad").unwrap_err().reason, NameReason::NotReady);

    // Before the tables are computed, and after.
    let (mut layer, _) = new_layer(true);
    for _ in 0..2 {
        refused(&mut layer);
        let found = read(&layer, "O30.C3.bad", ExpectedKind::Piece).unwrap();
        assert_eq!(found.object, Object::Piece(1000));
        assert_eq!(found.address, format!("Magic600.Piece|corner-letters-v1|{}|O30.C3.bad", ctx().model.model_id));
        assert_eq!(find(&layer, "O30.C3.bad").unwrap().matches, vec![found]);
    }
    assert_eq!(layer.names_table_builds(), (1, 0));
}

// ----- Jumbling -----

#[test]
fn layer_in_jumbling_copies_reads_and_finds_without_mutating() {
    let (mut layer, mut shell) = new_layer(false);
    // Pinning the twist menu alone provides the exact Context to names (no extra `set_exact_context` needed!).
    let menu = pinned_menu();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    layer.pin_menu(ctx(), menu).unwrap();
    assert!(!layer.names_ready(), "pin_menu must not build names eagerly");
    work_on(&mut layer, &mut shell, 30);

    let revision = layer.revision().to_json();
    let enter = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", revision)])).unwrap();
    assert!(committed(&enter));
    // Two jumble items at cap 0, the second undone: a pose off the lattice with a step to redo.
    for item in [12, 13] {
        let binding = Binding {
            request: wire::menu_request(&pin.set, &pin.order, item),
            cap: 0,
            operation: Operation::MenuDirect,
            menu: Some(pin.clone()),
        };
        let Value::Object(mut letter) = binding.to_json() else { panic!("binding is an object") };
        let cap = letter.remove("cap").expect("binding has cap");
        let revision = layer.revision().to_json();
        let args = json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", revision)]);
        let moved = shell.invoke(&mut layer, JUMBLE_TWIST_ROW, args).unwrap();
        assert!(committed(&moved), "item {item}: {:?}", moved.status);
    }
    undo(&mut layer, &mut shell);
    assert_eq!(layer.revision().mode, JUMBLE_ON_MODE);
    let off = layer.jumbled().expect("Jumble is on").state().off_lattice_count();
    assert!(off > 0, "the pose is on the lattice");
    let at = layer.position().moves;
    assert_eq!((at.undo, at.redo), (2, 1));

    // Still lazy before first name operation!
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    assert!(!layer.names_ready());

    let before = snapshot(&layer);
    assert!(before.poses.as_ref().is_some_and(|poses| *poses != before.labels), "the live state is the poses");

    // Copy, read back (1.0 + short + 0.4), find and be refused while Jumble is ON; each helper compares the live poses.
    let model = layer.revision().identity.clone();
    for (object, typed, canonical) in [
        (Object::Cell(13), "C14".to_owned(), "C14"),
        (Object::Orbit(30), "O30".to_owned(), "O30"),
        (Object::Piece(1000), format!("Magic600.Piece|corner-letters-v1|{model}|O30.C3.bad"), "piece 1000"),
        (Object::Position(1000), format!("Magic600.Position|corner-letters-v1|{model}|@O30.C3.bad"), "position 1000"),
        (Object::Slot(8577), format!("Magic600.Slot|corner-letters-v1|{model}|@O30.C3.bad:C20"), "slot 8577"),
        (Object::Sticker(8577), "O30.C3.bad:C20".to_owned(), "sticker 8577"),
    ] {
        let reference = CanonicalObjectRef::of(object);
        assert_eq!(copy_via_row(&mut layer, &mut shell, reference.clone(), CopyForm::Typed), typed);
        assert_eq!(copy_via_row(&mut layer, &mut shell, reference, CopyForm::Canonical), canonical);
        if !matches!(object, Object::Sticker(_)) {
            assert_eq!(read(&layer, &typed, ExpectedKind::Any).unwrap().object, object);
            assert_eq!(find(&layer, &typed).unwrap().matches[0].object, object);
        }
    }
    assert_eq!(read(&layer, "C3.bad", ExpectedKind::Piece).unwrap().object, Object::Piece(1000));
    assert_eq!(find(&layer, "@C3.bad:C20").unwrap().matches[0].object, Object::Slot(8577));
    assert_eq!(find(&layer, "C3.aaa").unwrap_err().reason, NameReason::Name(NameRefusal::CornerTwice));
    let nowhere = object_copy_args(&CanonicalObjectRef::of(Object::Piece(NP)), CopyForm::Typed);
    assert_eq!(invoke_refused(&mut layer, &mut shell, nowhere), code::NAMED_OBJECT_INVALID);

    let addr_04 = format!("Magic600.Position|incidence-address-v1|{model}|{OLD_WITNESS_1000}");
    let r04 = read(&layer, &addr_04, ExpectedKind::Position).unwrap();
    assert_eq!(r04.object, Object::Position(1000));
    assert!(r04.from_old_edition);
    assert_eq!(r04.address, format!("Magic600.Position|corner-letters-v1|{model}|@O30.C3.bad"));

    // Pose digest, mode, histories, workspace and journal are completely unchanged!
    assert_eq!(snapshot(&layer), before);
}

// ----- the limit, the tables and the figures -----

#[test]
fn find_result_bounding_preserves_neutral_order_and_counts_beyond() {
    let (layer, _shell) = new_layer(true);
    // 100 cells in an order that is neither ascending nor descending, so that a helper that sorts them is caught.
    let cells: Vec<usize> = (0..100).map(|at| (at * 37 + 11) % 100).collect();
    assert_eq!(cells.iter().collect::<BTreeSet<_>>().len(), 100);
    assert!(!cells.is_sorted() && !cells.iter().rev().is_sorted());
    let all: Vec<ResolvedObject> =
        cells.iter().map(|cell| layer.read_object(&format!("C{}", cell + 1), ExpectedKind::Cell).unwrap()).collect();
    let bounded = FindResult::bounded(all.clone(), FIND_LIMIT);
    assert_eq!((bounded.limit, bounded.beyond), (FIND_LIMIT, 100 - FIND_LIMIT));
    let kept: Vec<Object> = bounded.matches.iter().map(|found| found.object).collect();
    let given: Vec<Object> = cells[..FIND_LIMIT].iter().map(|&cell| Object::Cell(cell)).collect();
    assert_eq!(kept, given, "the given order stays");
    assert_eq!(bounded.matches, all[..FIND_LIMIT]);
    // At the limit and below it nothing lies beyond.
    for count in [0, 1, FIND_LIMIT] {
        let whole = FindResult::bounded(all[..count].to_vec(), FIND_LIMIT);
        assert_eq!((whole.matches.as_slice(), whole.beyond), (&all[..count], 0));
    }
}

/// A table that a thread made is read like the layer's own, and one that is there stays, whoever made it.
#[test]
fn a_table_made_elsewhere_is_taken_once() {
    let (layer, _) = new_layer(true);
    let [first, second] = [(); 2].map(|_| layer.names_build().expect("no table yet"));
    assert_eq!(layer.names_table_builds(), (0, 0), "nothing is made where it is only handed out");
    let table = std::thread::spawn(first).join().unwrap();
    layer.take_names(table);
    assert_eq!((layer.names_table_builds(), layer.names_build().is_none()), ((1, 0), true));
    assert_eq!(layer.read_object("O30.C3.bad", ExpectedKind::Any).unwrap().object, Object::Piece(1000));
    layer.take_names(second());
    assert_eq!(layer.names_table_builds(), (1, 0), "a second table came in");

    // A copy made the table meanwhile.
    let (mut layer, mut shell) = new_layer(true);
    let late = layer.names_build().unwrap();
    copy_typed(&mut layer, &mut shell, Object::Piece(1000));
    let copied = layer.names_estimated_capacity_bytes();
    layer.take_names(late());
    assert_eq!((layer.names_table_builds(), layer.names_estimated_capacity_bytes()), ((1, 0), copied));
    assert!(new_layer(false).0.names_build().is_none(), "without the exact model there is nothing to make it from");
}

/// The tables are computed where they are first needed and never again; the counts are taken where they are computed.
#[test]
fn the_tables_are_computed_once_and_only_when_needed() {
    let (mut layer, mut shell) = new_layer(true);
    let model = layer.revision().identity.clone();
    let piece = CanonicalObjectRef::of(Object::Piece(1000));
    let addr_04 = format!("Magic600.Position|incidence-address-v1|{model}|{OLD_WITNESS_1000}");

    // Not by a new layer, a context, an availability check or a refusal that needs no name.
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    assert!(layer.availability_for(OBJECT_COPY_ROW, &object_copy_args(&piece, CopyForm::Typed)).is_ok());
    let other = CanonicalObjectRef::for_model(Object::Piece(1000), "0".repeat(64));
    let other = object_copy_args(&other, CopyForm::Typed);
    assert_eq!(invoke_refused(&mut layer, &mut shell, other), IDENTITY_MISMATCH);
    assert!(!layer.names_ready());
    assert_eq!((layer.names_table_builds(), layer.names_estimated_capacity_bytes()), ((0, 0), 0));

    // The first copy computes the tables of names, and no later call does.
    copy_via_row(&mut layer, &mut shell, piece.clone(), CopyForm::Typed);
    assert!(layer.names_ready());
    assert_eq!(layer.names_table_builds(), (1, 0));
    let names_alone = layer.names_estimated_capacity_bytes();
    assert!(names_alone > 0);
    for cell in 1..=100 {
        layer.read_object(&format!("C{cell}"), ExpectedKind::Cell).unwrap();
        layer.find_names(&format!("C{cell}.0")).unwrap();
        layer.find_names(&format!("C{cell}.e")).unwrap_err();
    }
    copy_via_row(&mut layer, &mut shell, piece.clone(), CopyForm::Canonical);
    // A 0.4 address that is refused before its witness computes nothing either.
    layer.find_names(&addr_04.replace(&model, &"0".repeat(64))).unwrap_err();
    layer.find_names(&addr_04.replace("-v1", "-v2")).unwrap_err();
    assert_eq!((layer.names_table_builds(), layer.names_estimated_capacity_bytes()), ((1, 0), names_alone));

    // The first witness computes the tables of 0.4 addresses.
    for _ in 0..3 {
        assert_eq!(layer.find_names(&addr_04).unwrap().matches[0].object, Object::Position(1000));
        layer.find_names(&addr_04.replace("u1", "u9")).unwrap_err();
    }
    assert_eq!(layer.names_table_builds(), (1, 1));
    let with_old = layer.names_estimated_capacity_bytes();
    assert!(with_old > names_alone);

    // A restart ends the epoch and keeps both.
    layer.restart(Secret::fixed([12; 32]));
    copy_via_row(&mut layer, &mut shell, piece, CopyForm::Typed);
    assert!(layer.find_names(&addr_04).is_ok());
    assert_eq!((layer.names_table_builds(), layer.names_estimated_capacity_bytes()), ((1, 1), with_old));
}

/// Prints the figures of the tables (`--nocapture`): the time to compute the tables of names alone, the time of the
/// first 0.4 lookup, which computes the others, and beside them the time of an `object.copy` through the shell once the
/// tables exist. The bytes are an estimate of the capacity that the tables own, not measured memory. No time is judged.
#[test]
fn figures_of_the_tables() {
    let (mut layer, mut shell) = new_layer(true);
    let (kernel, exact) = (kernel(), ctx());
    let piece = CanonicalObjectRef::of(Object::Piece(1000));
    let addr_04 = format!("Magic600.Position|incidence-address-v1|{}|{OLD_WITNESS_1000}", exact.model.model_id);
    let ms = |from: Instant| from.elapsed().as_secs_f64() * 1000.0;

    let start = Instant::now();
    let names = Names::new(kernel, exact).expect("the names of the genuine model");
    let compute_names = ms(start);
    let names_alone = names.estimated_capacity_bytes();
    let start = Instant::now();
    assert_eq!(names.read_old_address(&addr_04), Ok(Object::Position(1000)));
    let first_old_lookup = ms(start);
    let start = Instant::now();
    assert_eq!(names.read_old_address(&addr_04), Ok(Object::Position(1000)));
    let later_old_lookup = ms(start);
    assert_eq!(names.old_table_builds(), 1);
    let with_old = names.estimated_capacity_bytes();

    copy(&mut layer, &mut shell, &piece, CopyForm::Typed);
    let args = object_copy_args(&piece, CopyForm::Canonical);
    let start = Instant::now();
    let receipt = shell.invoke(&mut layer, OBJECT_COPY_ROW, args).unwrap();
    let dispatch = ms(start);
    assert_eq!(layer.copied_text(&receipt), Some("piece 1000"));
    assert_eq!(layer.names_table_builds(), (1, 0));

    eprintln!(
        "NAMES_FIGURES compute_names_ms={compute_names:.3} first_0_4_lookup_ms={first_old_lookup:.3} \
         later_0_4_lookup_ms={later_old_lookup:.3} object_copy_dispatch_ms={dispatch:.3} \
         estimated_capacity_bytes={names_alone} estimated_capacity_with_0_4_bytes={with_old}"
    );
}
