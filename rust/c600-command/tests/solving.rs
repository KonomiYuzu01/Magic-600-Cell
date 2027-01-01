//! K2 P4-03. Source fixtures, using the full kernel and the pinned I_a menu.
use std::path::Path;
use std::sync::{Arc, OnceLock};

use c600_command::keys::{Arg, BindingSpec, Destination, Pressed, Route, RoutingClass};
use c600_command::{
    code, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, Invocation, MemoryStore, Overlay,
    Provenance, Receipt, Secret, Shell, Status, Table, TransactionKind, RECORD_ROW,
};
use c600_jumble::rotation;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::Kernel;

const APPEND: &str = "operation.phase.append_twist";
const EDIT: &str = "operation.phase.edit";
const TARGET: &str = "target.current.set";
const CORE: &str = "solving/draft/core";
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
const SECRET: [u8; 32] = [7; 32];

fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let assets = repo.join("assets");
        let kernel = Arc::new(Kernel::load(&assets).unwrap());
        let context = Arc::new(Context::load(&assets).unwrap());
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (kernel, context, menu)
    })
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn item(index: u64) -> Binding {
    Binding {
        request: menu_request(SET, ORDER, index),
        cap: 17,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: SET.into(), order: ORDER.into() }),
    }
}

fn turn(index: u64) -> Value {
    let Value::Object(mut rotation) = item(index).to_json() else { unreachable!() };
    let cap = rotation.remove("cap").unwrap();
    json::object([("cap", cap), ("rotation", Value::Object(rotation)), ("phase", text("Core"))])
}

fn retained(index: u64) -> Vec<i64> {
    let (_, context, menu) = model();
    let menu = Menu::from_record(context, menu).unwrap();
    let resolved = rotation::resolve(context, Some(&menu), &item(index)).unwrap();
    rotation::retained_word(context, &resolved).unwrap()
}

fn reopen(store: MemoryStore) -> Result<CommandLayer, Error> {
    CommandLayer::open(model().0.clone(), Table::h08().with_drafts(), Secret::fixed(SECRET), store)
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

fn fixture() -> Fixture {
    let (kernel, context, menu) = model();
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08().with_drafts(),
        Secret::fixed(SECRET),
        MemoryStore::default(),
        "solve",
        kernel.solved(),
        kernel.protected_set(&[]).unwrap(),
    );
    layer.pin_menu(context.clone(), Menu::from_record(context, menu).unwrap()).unwrap();
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn write(&mut self, row: &str, args: Value) {
        let mut expected = self.layer.revision().clone();
        expected.workspace += 1;
        let answer = self.call(row, args.clone());
        assert!(
            matches!(answer.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{row}: {:?}",
            answer.status
        );
        assert_eq!(self.layer.revision(), &expected);
        let tx = self.layer.store().log.last().unwrap();
        assert_eq!(
            (&*tx.row, &tx.kind, &tx.pre, &tx.post),
            (row, &TransactionKind::Record, &expected.digest, &expected.digest)
        );
        assert!(self.layer.availability_for(row, &args).is_ok());
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let before = self.layer.revision().clone();
        let answer = self.call(row, json::object([("hint", hint.to_json())]));
        assert_eq!(answer.status.code(), None, "{row}: {:?}", answer.status);
        assert_eq!(self.layer.revision().digest, before.digest);
        assert_eq!(self.layer.revision().workspace, before.workspace + 1);
    }

    fn round_trip(&mut self, name: &str, before: Option<c600_command::RecordValue>) {
        let after = self.layer.record(name).unwrap().clone();
        self.step(Direction::Undo);
        assert_eq!(self.layer.record(name), before.as_ref());
        self.step(Direction::Redo);
        assert_eq!(self.layer.record(name), Some(&after));
        let restored = reopen(self.layer.store().clone()).unwrap();
        assert!(restored.recovery().is_none());
        assert_eq!(restored.records(), self.layer.records());
        assert_eq!(restored.revision().digest, self.layer.revision().digest);
    }
}

#[test]
fn b1_step_3_appends_at_a_nonzero_cap_without_a_move() {
    let mut f = fixture();
    f.write(APPEND, turn(2));
    assert_eq!(f.layer.store().log.len(), 1);
    assert_eq!(f.layer.records()[CORE].version, 1);
    assert!(f.layer.preview().is_none());
    f.round_trip(CORE, None);
    f.layer = reopen(f.layer.store().clone()).unwrap();
    assert_eq!(f.layer.current_draft().unwrap(), [vec![], retained(2), vec![]]);
    assert_eq!(f.layer.availability(APPEND).unwrap_err().code, code::ROW_NOT_BUILT);
    let receipt = f.call("operation.preview", preview());
    assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
    assert_eq!(f.layer.run_jobs(), 1);
    assert_eq!(f.layer.preview().unwrap().resolved.as_ref().unwrap().letters, retained(2));
}

fn edit(phase: &str, word: Value) -> Value {
    json::object([("phase", text(phase)), ("word", word)])
}

fn typed(word: &str) -> Value {
    json::object([("text", text(word))])
}

fn reference(name: &str) -> Value {
    json::object([("record", text(name))])
}

fn preview() -> Value {
    json::object([("draft", c600_command::solving::draft_ref())])
}

fn target(piece: i64, destination: i64) -> Value {
    json::object([("piece", Value::Int(piece)), ("destination", Value::Int(destination))])
}

fn picks() -> (i64, i64, i64) {
    let kernel = &model().0;
    let rows = kernel.positions(&kernel.solved(), &(0..1200).collect::<Vec<_>>()).unwrap();
    let first = rows.iter().find(|r| r.orbit >= 0).unwrap();
    let same = rows.iter().find(|r| r.orbit == first.orbit && r.piece != first.piece).unwrap();
    let other = rows.iter().find(|r| r.orbit >= 0 && r.orbit != first.orbit).unwrap();
    (first.piece as i64, same.piece as i64, other.piece as i64)
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn pick_origin(
        &self,
        _: &[u8],
        _: &std::collections::BTreeMap<String, String>,
    ) -> Option<c600_command::PickOrigin> {
        Some(c600_command::PickOrigin::Producer(PROGRAM.replace("imported", "own").replace("run", "list")))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        if block == b"blocked" {
            return Err(Error::new(code::NOT_GRANTED, "blocked origin"));
        }
        Ok(())
    }
}

fn stored(name: &str, origin: &str) -> Value {
    json::object([
        ("record", text(name)),
        ("provenance", text(origin)),
        ("payload", Value::Array(vec![Value::Int(619)])),
    ])
}

impl Fixture {
    fn refused(&mut self, row: &str, args: Value, expected: &str) {
        let before = (self.layer.revision().clone(), self.layer.records().clone(), self.layer.store().log.len());
        let answer = self.call(row, args);
        assert_eq!(answer.status.code(), Some(expected), "{row}: {:?}", answer.status);
        assert_eq!(self.layer.revision(), &before.0);
        assert_eq!(self.layer.records(), &before.1);
        assert_eq!(self.layer.store().log.len(), before.2);
    }
}

#[test]
fn target_binds_a_piece_and_an_independent_position() {
    let mut f = fixture();
    let (piece, destination, other) = picks();
    f.write(TARGET, target(piece, destination));
    f.round_trip("solving/target", None);
    let restored = reopen(f.layer.store().clone()).unwrap();
    let saved = restored.current_target().unwrap();
    assert_eq!((saved.piece, saved.destination, saved.current), (piece, destination, true));
    f.refused(TARGET, target(piece, other), code::NAMED_OBJECT_INVALID);
    f.refused(TARGET, target(piece, 177120), code::NAMED_OBJECT_INVALID);
    f.refused(TARGET, target(-1, destination), code::NAMED_OBJECT_INVALID);
    f.refused(
        TARGET,
        json::object([("piece", Value::Null), ("destination", Value::Int(destination))]),
        code::ARGUMENT_FORM,
    );
}

#[test]
fn both_picks_must_be_present_and_fresh_at_dispatch() {
    let mut f = fixture();
    let (piece, destination, _) = picks();
    let old = f.layer.revision().clone();
    f.write(EDIT, edit("Core", typed("word[1]")));
    let now = f.layer.revision().clone();
    for (from, to) in [(&old, &now), (&now, &old)] {
        let error = f.shell.set_picked_target(&mut f.layer, Some((piece, from)), Some((destination, to))).unwrap_err();
        assert_eq!(error.code, code::REVISION_CHANGED);
    }
    let error = f.shell.set_picked_target(&mut f.layer, None, Some((destination, &now))).unwrap_err();
    assert_eq!(error.code, code::ARGUMENT_FORM);
    assert_eq!(f.layer.revision(), &now);
    assert!(f.layer.current_target().is_none());
    let answer = f.shell.set_picked_target(&mut f.layer, Some((piece, &now)), Some((destination, &now))).unwrap();
    assert!(matches!(answer.status, Status::Completed(_)));
    assert!(f.layer.current_target().unwrap().current);
}

#[test]
fn append_resolves_inverses_and_refuses_identity_and_wrong_menu() {
    let mut f = fixture();
    let malformed = json::object([("cap", Value::Int(17)), ("rotation", Value::Null), ("phase", text("Core"))]);
    let code = c600_kernel::request::codes::ROTATION_REQUEST_MALFORMED;
    assert_eq!(f.layer.availability_for(APPEND, &malformed).unwrap_err().code, code);
    f.refused(APPEND, malformed, code);
    f.refused(APPEND, turn(0), c600_kernel::codes::RECIPE_SHAPE);
    f.refused(APPEND, turn(12), c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON);
    let Value::Object(mut bad) = turn(2) else { unreachable!() };
    let Some(Value::Object(rotation)) = bad.get_mut("rotation") else { unreachable!() };
    let Some(Value::Object(menu)) = rotation.get_mut("menu") else { unreachable!() };
    menu.insert("order".into(), text(SET));
    f.refused(APPEND, Value::Object(bad), c600_kernel::request::codes::MENU_BINDING_MISMATCH);
    f.write(APPEND, turn(2));
    let before = f.layer.record(CORE).cloned();
    f.write(APPEND, turn(5));
    f.round_trip(CORE, before);
    let start = f.layer.snapshot().digest().to_owned();
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let built = f.layer.preview().unwrap();
    assert_eq!(built.resolved.as_ref().unwrap().letters, [retained(2), retained(5)].concat());
    assert_eq!(built.end.as_ref().unwrap().digest(), start);
}

#[test]
fn edit_replaces_one_phase_and_rejects_incomplete_words_atomically() {
    let mut f = fixture();
    let (letters, echo) = c600_command::solving::typed_word("word[+1, -12]").unwrap();
    assert_eq!(letters, [1, -12]);
    assert_eq!(echo, "C1(ad)(bc) C6(abc)");
    f.write(EDIT, edit("Core", typed("word[+1, -12]")));
    assert_eq!(f.layer.current_draft().unwrap()[1], letters);
    let first = f.layer.record(CORE).cloned();
    f.write(
        EDIT,
        edit("Core", c600_command::word_draft(&json::parse(br#"[{"kind":"word","moves":[3,-4]}]"#).unwrap())),
    );
    f.round_trip(CORE, first);
    assert_eq!(f.layer.current_draft().unwrap()[1], [3, -4]);
    for bad in ["", "word[1,", "word[1,]", "word[1, ?]", "word[0]", "word[1201]", "word[+]", "word[2] extra"] {
        f.refused(EDIT, edit("Core", typed(bad)), code::ARGUMENT_FORM);
    }
    f.refused(EDIT, edit("phase-1", typed("word[3]")), code::ARGUMENT_FORM);
    f.refused(EDIT, edit("Core", reference("missing")), code::NAMED_OBJECT_INVALID);
    f.refused(EDIT, edit("Core", reference("solving/draft")), code::NAMED_OBJECT_INVALID);
    f.refused(
        EDIT,
        edit("Core", json::object([("recipe", Value::Null), ("text", text("word[1]"))])),
        code::ARGUMENT_FORM,
    );
}

#[test]
fn preview_reads_all_three_phases_even_when_one_is_empty() {
    let mut f = fixture();
    f.write(EDIT, edit("Core", typed("word[3]")));
    f.write(EDIT, edit("Prepare", typed("word[2, -4]")));
    let receipt = f.call("operation.preview", preview());
    let Status::Running(id) = receipt.status else { panic!("{receipt:?}") };
    f.layer.run_jobs();
    let resolved = f.layer.preview().unwrap().resolved.as_ref().unwrap();
    assert_eq!(resolved.letters, [2, -4, 3]);
    assert_eq!(resolved.reads.len(), 3);
    let mut frames = c600_command::HeadlessFrames::new();
    frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    f.write(EDIT, edit("Cleanup", typed("word[-2]")));
    assert_eq!(f.layer.availability("operation.execute").unwrap_err().code, code::REVISION_CHANGED);
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    assert_eq!(f.layer.preview().unwrap().resolved.as_ref().unwrap().letters, [2, -4, 3, -2]);
}

#[test]
fn record_parts_pin_version_digest_and_admission_without_copying_letters() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    f.write(RECORD_ROW, stored("source", "ok"));
    f.write(RECORD_ROW, stored("denied", "blocked"));
    f.refused(EDIT, edit("Core", reference("denied")), code::NOT_GRANTED);
    f.write(EDIT, edit("Core", reference("source")));
    let pin = c600_command::RecordRead::of("source", f.layer.records().get("source"));
    let payload = &f.layer.record(CORE).unwrap().payload;
    assert_eq!(payload.get("parts"), Some(&Value::Array(vec![pin.to_json()])));
    f.write(APPEND, turn(2));
    f.layer = reopen(f.layer.store().clone()).unwrap();
    assert!(f.layer.recovery().is_none());
    f.layer.set_provenance(Box::new(Reader));
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let draft = f.layer.preview().unwrap().resolved.as_ref().unwrap();
    assert!(draft.reads.contains(&pin));
    assert_eq!(draft.letters, [vec![619], retained(2)].concat());
    let id = f.layer.preview().unwrap().id;
    c600_command::HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    f.write(RECORD_ROW, stored("source", "ok"));
    assert_eq!(f.layer.availability("operation.execute").unwrap_err().code, code::REVISION_CHANGED);
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    f.write(RECORD_ROW, stored("source", "changed"));
    f.refused("operation.preview", preview(), code::REVISION_CHANGED);
}

#[test]
fn solving_rows_are_shell_only_and_need_the_retained_head() {
    let mut f = fixture();
    let rows = [(APPEND, turn(2)), (EDIT, edit("Cleanup", typed("word[-3]"))), (TARGET, target(1, 1))];
    for (row, args) in &rows {
        let call = f.shell.prepare(&f.layer, row, args.clone()).unwrap();
        let receipt = f.layer.invoke(&Caller::Runtime { run: "run".into() }, call);
        assert_eq!(receipt.status.code(), Some(code::NOT_GRANTED), "{row}");
    }
    assert!(f.layer.store().log.is_empty());
    let revision = f.layer.revision().to_json();
    assert!(matches!(
        f.call(c600_command::JUMBLE_ON_ROW, json::object([("revision", revision)])).status,
        Status::Committed(_)
    ));
    for (row, args) in rows {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
        f.refused(row, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    }
}

#[test]
fn reserved_records_reject_foreign_writes_and_damaged_replay() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    for name in [CORE, "solving/draft", "solving/target"] {
        f.refused(RECORD_ROW, stored(name, "ok"), code::ARGUMENT_FORM);
    }
    f.write(APPEND, turn(2));
    let store = f.layer.store().clone();
    for change in 0..4 {
        let mut bad = store.clone();
        let tx = &mut bad.log[0];
        let write = tx.record.as_mut().unwrap();
        match change {
            0 => write.name = "ordinary".into(),
            1 => tx.row = RECORD_ROW.into(),
            2 => tx.caller = Caller::Runtime { run: "run".into() },
            _ => write.value.as_mut().unwrap().payload = Value::Null,
        }
        let opened = reopen(bad).unwrap();
        assert_eq!(opened.recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION);
        assert!(opened.records().is_empty());
    }
}

#[test]
fn agt01_native_rows_cannot_be_served() {
    let mut f = fixture();
    for row in [TARGET, APPEND, EDIT] {
        let overlay = c600_command::Overlay { module: "tools/test".into(), entry: "run".into() };
        assert_eq!(f.layer.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT);
    }
    f.write(EDIT, edit("Core", typed("word[1]")));
    assert!(reopen(f.layer.store().clone()).unwrap().recovery().is_none());
}

fn recipe(lengths: &[usize]) -> Value {
    let steps = lengths
        .iter()
        .map(|&n| json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(1); n]))]));
    json::object([("recipe", Value::Array(steps.collect()))])
}

#[test]
fn agt02_long_phases_preview_and_execute_in_order() {
    let mut f = fixture();
    for phase in ["Prepare", "Core"] {
        f.write(EDIT, edit(phase, recipe(&[60_000])));
    }
    f.write(EDIT, edit("Cleanup", typed("word[-2]")));
    let receipt = f.call("operation.preview", preview());
    let Status::Running(id) = receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!(f.layer.run_jobs(), 1);
    let p = f.layer.preview().unwrap();
    let steps = p.recipe.steps();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0], c600_kernel::Step::Word(vec![1; 60_000]));
    assert_eq!(steps[1], steps[0]);
    assert_eq!(steps[2], c600_kernel::Step::Word(vec![-2]));
    c600_command::HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert!(matches!(done.status, Status::Committed(_)));
    assert_eq!(f.layer.head_entry().unwrap().1, 120_001);
}

#[test]
fn agt02_one_phase_accepts_multiple_steps_and_reopens() {
    let mut f = fixture();
    f.write(EDIT, edit("Core", recipe(&[100_000, 20_000])));
    f.layer = reopen(f.layer.store().clone()).unwrap();
    assert!(f.layer.recovery().is_none());
    assert_eq!(f.layer.current_draft().unwrap()[1].len(), 120_000);
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.write(EDIT, edit("Core", recipe(&[1; 256])));
    for bad in [recipe(&[1; 257]), recipe(&[100_001])] {
        f.refused(EDIT, edit("Core", bad), c600_kernel::codes::RECIPE_SHAPE);
    }
}

#[test]
fn agt02_the_primitive_ceiling_covers_the_whole_draft() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    // Share one source so the phase records themselves stay small.
    let args = json::object([
        ("record", text("million")),
        ("provenance", text("ok")),
        ("payload", Value::Array(vec![Value::Int(1); 1_000_000])),
    ]);
    assert!(matches!(f.call(RECORD_ROW, args).status, Status::Completed(_)));
    for phase in ["Core", "Prepare", "Cleanup"] {
        let edit = edit(phase, reference("million"));
        assert!(matches!(f.call(EDIT, edit).status, Status::Completed(_)));
    }
    let before = f.layer.revision().clone();
    assert_eq!(f.call(APPEND, turn(2)).status.code(), Some(c600_kernel::codes::PRIMITIVE_CEILING));
    assert_eq!(f.layer.revision(), &before);
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
}

const PROGRAM: &str = r#"{"author":"imported","producer":{"kind":"program","module":{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},"entry":"run"},"profile":"solving","parts":[],"declassified":[]}"#;

#[test]
fn agt03_manual_setup_preserves_a_later_program_label() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    f.write(RECORD_ROW, stored("manual", r#"{"author":"own","producer":{"kind":"manual"}}"#));
    f.write(RECORD_ROW, stored("script", PROGRAM));
    f.write(EDIT, edit("Prepare", reference("manual")));
    f.write(EDIT, edit("Core", reference("script")));
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let source = f.layer.preview().unwrap().source.as_ref().expect("program origin");
    assert_eq!(source.get("author"), Some(&text("imported")));
    assert_eq!(source.get("program").unwrap().get("entry"), Some(&text("run")));
    assert!(source.get("sources").is_none());

    f.write(RECORD_ROW, stored("picked", r#"{"author":"own","producer":{"kind":"manual"},"profile":"solving","parts":[],"declassified":[],"pick":{}}"#));
    f.write(EDIT, edit("Cleanup", reference("picked")));
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let summary = f.layer.preview().unwrap().summary();
    let source = summary.get("source").unwrap();
    let labels = source.get("sources").unwrap().as_array().unwrap();
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[0].get("program").unwrap().get("entry"), Some(&text("run")));
    assert_eq!(labels[1].get("program").unwrap().get("entry"), Some(&text("list")));
    assert_eq!(source.get("classes"), Some(&Value::Array(vec![text("imported"), text("own")])));
    // Every program that had a part in the draft stands in `tools`, once (K2 P3).
    let tools = source.get("tools").unwrap().as_array().unwrap();
    let entries = tools.iter().map(|tool| tool.get("program").unwrap().get("entry").unwrap().clone());
    assert_eq!(entries.collect::<Vec<_>>(), [text("run"), text("list")]);

    // The labels follow the draft, so the first program's stands for the word. `tools` keeps the order of its bytes.
    f.write(EDIT, edit("Prepare", reference("picked")));
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let summary = f.layer.preview().unwrap().summary();
    let source = summary.get("source").unwrap();
    let entries = |of: &str| -> Vec<Value> {
        let listed = source.get(of).unwrap().as_array().unwrap().iter();
        listed.map(|label| label.get("program").unwrap().get("entry").unwrap().clone()).collect()
    };
    assert_eq!(source.get("program").unwrap().get("entry"), Some(&text("list")));
    assert_eq!(entries("sources"), [text("list"), text("run")]);
    assert_eq!(entries("tools"), [text("run"), text("list")]);
}

/// A draft of several words read the state when the program of one of them did (owner, 31 December 2026, Q9.5): the label
/// that stands for the preview says so, whichever word comes first.
#[test]
fn a_draft_with_one_word_of_a_program_that_read_the_state_says_so() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    let read = PROGRAM.replace("imported", "own").replace(r#""entry":"run""#, r#""entry":"reader""#);
    let read = read.replace(r#""profile""#, r#""depends":{"choices":[],"read_state":"yes"},"profile""#);
    f.write(RECORD_ROW, stored("blind", PROGRAM));
    f.write(RECORD_ROW, stored("reader", &read));
    f.write(EDIT, edit("Prepare", reference("blind")));
    f.write(EDIT, edit("Core", reference("blind")));
    for (core, told) in [("blind", None), ("reader", Some(Value::Bool(true)))] {
        f.write(EDIT, edit("Core", reference(core)));
        assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
        f.layer.run_jobs();
        let source = f.layer.preview().unwrap().source.as_ref().expect("program origin");
        assert_eq!(source.get("program").unwrap().get("entry"), Some(&text("run")));
        assert_eq!(source.get("read_state"), told.as_ref(), "{core}: {}", source.canonical());
    }
}

#[test]
fn agt04_target_tracks_the_restored_state() {
    let mut f = fixture();
    let (piece, destination, _) = picks();
    f.write(TARGET, target(piece, destination));
    let picked = f.layer.revision().clone();
    let Value::Object(mut args) = turn(2) else { unreachable!() };
    args.remove("phase");
    assert!(matches!(f.call("twist.apply", Value::Object(args)).status, Status::Committed(_)));
    assert!(!f.layer.current_target().unwrap().current);
    let stale = f.shell.set_picked_target(&mut f.layer, Some((piece, &picked)), Some((destination, &picked)));
    assert_eq!(stale.unwrap_err().code, code::REVISION_CHANGED);
    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
    let undo = f.call("session.undo", json::object([("hint", hint.to_json())]));
    assert!(matches!(undo.status, Status::Committed(_)));
    assert_eq!(f.layer.revision().head, "e0");
    assert!(f.layer.current_target().unwrap().current);
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    assert!(reopen(f.layer.store().clone()).unwrap().current_target().unwrap().current);
}

#[test]
fn agt07_empty_edit_is_one_undoable_step() {
    let mut f = fixture();
    for empty in [typed("word[ ]"), recipe(&[])] {
        f.write(EDIT, edit("Core", typed("word[2]")));
        let before = f.layer.record(CORE).cloned();
        f.write(EDIT, edit("Core", empty));
        f.round_trip(CORE, before);
        assert!(f.layer.current_draft().unwrap()[1].is_empty());
        f.refused("operation.preview", preview(), code::NAMED_OBJECT_INVALID);
        f.write(APPEND, turn(2));
        assert_eq!(f.layer.current_draft().unwrap()[1], retained(2));
    }
}

#[test]
fn agt07_redone_phase_reads_the_restored_record() {
    let mut f = fixture();
    f.layer.set_provenance(Box::new(Reader));
    f.write(RECORD_ROW, stored("source", "ok"));
    f.write(EDIT, edit("Core", reference("source")));
    for dir in [Direction::Undo, Direction::Undo, Direction::Redo, Direction::Redo] {
        f.step(dir);
    }
    f.layer = reopen(f.layer.store().clone()).unwrap();
    f.layer.set_provenance(Box::new(Reader));
    assert_eq!(f.layer.current_draft().unwrap()[1], [619]);
    assert!(matches!(f.call("operation.preview", preview()).status, Status::Running(_)));
    f.layer.run_jobs();
    let read = &f.layer.preview().unwrap().resolved.as_ref().unwrap().reads[0];
    assert_eq!(read.version, 3);
}

#[test]
fn host_examples() {
    let mut f = fixture();
    let (piece, destination, other) = picks();
    for (row, args, refusal) in [
        (TARGET, target(piece, destination), None),
        (APPEND, turn(2), None),
        (EDIT, edit("Prepare", typed("word[+1, -12]")), None),
        (TARGET, target(piece, other), Some(code::NAMED_OBJECT_INVALID)),
        (APPEND, turn(0), Some(c600_kernel::codes::RECIPE_SHAPE)),
        (EDIT, edit("Prepare", typed("word[1,]")), Some(code::ARGUMENT_FORM)),
    ] {
        let call = f.shell.prepare(&f.layer, row, args.clone()).unwrap();
        let request = json::object([
            ("caller", Caller::Shell.to_json()),
            ("command", text(&call.command)),
            ("session", text("solve")),
            ("epoch", Value::Int(call.epoch as i64)),
            ("token", Value::Null),
            ("row", text(row)),
            ("args", args),
        ]);
        let reply = f.shell.send(&mut f.layer, call);
        assert_eq!(c600_command::digest(&request), reply.request);
        assert_eq!(reply.status.code(), refusal);
        println!("{}", json::object([("call", request), ("reply", reply.to_json())]).canonical());
    }
}

const DESTINATION: &str = "input.destination.set";
const PHASE: &str = "operation.phase.select";

fn to(destination: &str) -> Value {
    json::object([("destination", text(destination))])
}

/// K2, the draft route. Never: the switch is a step of the solve, or somebody other than the solver's own shell sets it. The
/// shell carries both rows out for every caller of its own, and the layer refuses them in words to a call that goes past
/// the shell and to a run.
#[test]
fn the_shell_carries_out_the_rows_of_the_route_and_the_layer_none() {
    let mut f = fixture();
    let stands = |f: &Fixture| (f.layer.position(), f.layer.records().clone(), f.layer.store().log.len());
    let before = stands(&f);
    assert_eq!(f.shell.route(), Route::START);
    let core = json::object([("phase", text("Core"))]);
    for (row, args) in [(DESTINATION, to("draft")), (PHASE, core.clone())] {
        let answer = f.call(row, args.clone());
        assert!(matches!(answer.status, Status::Accepted), "{row}: {:?}", answer.status);
        let palette = f.shell.read_palette(&f.layer).clone();
        assert_eq!(palette.entry(row).expect(row).availability, Ok(()), "{row}");

        let epoch = f.layer.revision().epoch;
        let past = |command: &str| Invocation {
            command: format!("{command}/{row}"),
            row: row.into(),
            args: args.clone(),
            token: None,
            epoch,
            budget: None,
        };
        let Status::Refused(why) = f.layer.invoke(&Caller::Shell, past("past")).status else { panic!("{row}") };
        assert_eq!((why.code, why.detail), (code::ROW_NOT_BUILT, format!("`{row}` is not in this build yet")));
        let run = Caller::Runtime { run: "stray".into() };
        let Status::Refused(why) = f.layer.invoke(&run, past("run")).status else { panic!("{row} of a run") };
        assert!(!why.detail.is_empty());
        let mut table = Table::h08().with_drafts();
        let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
        assert_eq!(table.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    assert_eq!(f.shell.route(), Route { destination: Destination::Draft, phase: "Core" });
    assert_eq!(stands(&f), before);
    f.shell.restart(Secret::fixed(SECRET));
    assert_eq!(f.shell.route(), Route { destination: Destination::Live, phase: "Core" });
}

/// Never: the shell's own key route sends a turn to another place or phase than the shown one. A press that waited while the
/// route changed is refused, and a key that means the same by every route is not.
#[test]
fn the_shells_key_route_goes_by_the_route() {
    let mut f = fixture();
    let fixed = |args: &Value, name: &str| Arg::Fixed(args.get(name).unwrap().clone());
    let args = turn(2);
    let turning = || vec![("cap", fixed(&args, "cap")), ("rotation", fixed(&args, "rotation"))];
    let bound = |row: &str, args| BindingSpec::new(&["F7"], RoutingClass::Global, row, args);
    f.shell.bind(bound("twist.apply", turning()).only(Destination::Live)).unwrap();
    let appending = [turning(), vec![("phase", Arg::Phase)]].concat();
    f.shell.bind(bound(APPEND, appending).only(Destination::Draft)).unwrap();
    let press = |f: &mut Fixture, key: &str, route: Option<Route>| {
        f.shell.press_at(&mut f.layer, key, false, Pressed { route, ..Pressed::default() }).map(Option::unwrap)
    };
    let live = f.shell.route();
    assert!(matches!(press(&mut f, "F7", Some(live)).unwrap().status, Status::Committed(_)));
    let (head, none) = (f.layer.revision().digest.clone(), Vec::<i64>::new());
    let draft = |f: &Fixture| f.layer.current_draft().unwrap();
    f.call(DESTINATION, to("draft"));
    let prepare = f.shell.route();
    f.call(PHASE, json::object([("phase", text("Cleanup"))]));
    let cleanup = f.shell.route();
    for route in [None, Some(cleanup)] {
        assert!(matches!(press(&mut f, "F7", route).unwrap().status, Status::Completed(_)));
    }
    assert_eq!(draft(&f), [none.clone(), none.clone(), [retained(2), retained(2)].concat()]);
    // A call that names the puzzle, as a menu's or a recording's step can, goes past the route no more than a key does.
    let args =
        json::object([("cap", args.get("cap").unwrap().clone()), ("rotation", args.get("rotation").unwrap().clone())]);
    let why = f.shell.invoke(&mut f.layer, "twist.apply", args).unwrap_err();
    assert_eq!(why.detail, "this turn is for the puzzle, and turns go to Cleanup of the draft now");
    for old in [live, prepare] {
        let why = press(&mut f, "F7", Some(old)).unwrap_err();
        assert_eq!(why.code, code::REVISION_CHANGED);
        assert!(why.detail.ends_with("and they go to Cleanup of the draft now"), "{}", why.detail);
    }
    f.call(DESTINATION, to("live"));
    assert_eq!(press(&mut f, "F7", Some(cleanup)).unwrap_err().code, code::REVISION_CHANGED);
    assert_eq!((f.layer.revision().digest.clone(), draft(&f)[2].len()), (head, 2 * retained(2).len()));
    let hint = f.layer.desk_hint(Direction::Undo).unwrap();
    let undone = f.call("desk.undo", json::object([("hint", hint.to_json())]));
    assert_eq!(undone.status.code(), None, "an undo is no turn: {:?}", undone.status);
    assert_eq!(draft(&f)[2], retained(2));
}

// ----- after a commit (owner, 31 December 2026, Q5.3) -----

const NONE: [Vec<i64>; 3] = [vec![], vec![], vec![]];

fn take_back() -> Value {
    edit("Prepare", reference("solving/draft"))
}

fn taken_back(f: &mut Fixture) {
    let receipt = f.call(EDIT, take_back());
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
}

fn commit(f: &mut Fixture, frames: &mut c600_command::HeadlessFrames) {
    commit_of(f, frames, preview());
}

fn commit_of(f: &mut Fixture, frames: &mut c600_command::HeadlessFrames, word: Value) {
    let Status::Running(id) = f.call("operation.preview", word).status else { panic!("no preview") };
    f.layer.run_jobs();
    frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    let built = f.layer.preview().unwrap().id as i64;
    let answer = f.call("operation.execute", json::object([("preview", Value::Int(built))]));
    assert!(matches!(answer.status, Status::Committed(_)), "{:?}", answer.status);
}

fn go(f: &mut Fixture, direction: Direction) {
    let hint = f.layer.undo_hint(direction).unwrap();
    let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
    assert_eq!(f.call(row, json::object([("hint", hint.to_json())])).status.code(), None);
}

fn draft(f: &Fixture) -> [Vec<i64>; 3] {
    f.layer.current_draft().unwrap()
}

/// Never: a committed step stands in the draft as if it still had to be done, or a step back and forward tells it otherwise
/// than the press did, or the next opening does.
#[test]
fn a_commit_empties_the_draft_and_an_undo_of_it_brings_the_steps_back() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Prepare", typed("word[2]")));
    f.write(EDIT, edit("Core", typed("word[3, 4]")));
    let whole = draft(&f);
    assert_eq!(f.layer.just_committed(), None);
    commit(&mut f, &mut frames);
    assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(3)));
    assert!(f.layer.draft_phases().iter().all(|phase| phase.parts.is_empty() && phase.word == Ok(vec![])));
    f.refused("operation.preview", preview(), code::NAMED_OBJECT_INVALID);
    f.refused(
        "operation.cleanup.from_prepare",
        json::object([("draft", c600_command::solving::draft_ref())]),
        code::NAMED_OBJECT_INVALID,
    );
    go(&mut f, Direction::Undo);
    assert_eq!((draft(&f), f.layer.just_committed()), (whole.clone(), None));
    go(&mut f, Direction::Redo);
    assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(3)));
    // A turn on the puzzle is no step of the draft.
    let Value::Object(mut live) = turn(2) else { unreachable!() };
    live.remove("phase");
    let answer = f.shell.invoke(&mut f.layer, "twist.apply", Value::Object(live)).unwrap();
    assert!(matches!(answer.status, Status::Committed(_)), "{:?}", answer.status);
    assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(3)));
    go(&mut f, Direction::Undo);
    // The line is of the opening in which the solver committed. What the draft holds is of the solve.
    let restored = reopen(f.layer.store().clone()).unwrap();
    assert!(restored.recovery().is_none());
    assert_eq!((restored.current_draft().unwrap(), restored.just_committed()), (NONE, None));
    f.write(EDIT, edit("Core", typed("word[5]")));
    assert_eq!((draft(&f), f.layer.just_committed()), ([vec![], vec![5], vec![]], None));
    let restored = reopen(f.layer.store().clone()).unwrap();
    assert_eq!(restored.current_draft().unwrap(), draft(&f));
    f.step(Direction::Undo);
    assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(3)));
}

/// The draft as it stands in `f` and in the solve opened again.
fn stood(f: &Fixture) -> [Vec<i64>; 3] {
    let restored = reopen(f.layer.store().clone()).unwrap();
    assert!(restored.recovery().is_none());
    assert_eq!(restored.current_draft().unwrap(), draft(f));
    draft(f)
}

/// Never: an undo of a commit changes the draft that the solver has gone on with since, or mixes the committed steps into
/// it; or an undo of a draft step puts committed steps into the draft that are on the puzzle.
#[test]
fn the_moves_and_the_draft_go_back_without_each_other() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Prepare", typed("word[2]")));
    f.write(EDIT, edit("Core", typed("word[3]")));
    let first = stood(&f);
    commit(&mut f, &mut frames);
    f.write(EDIT, edit("Core", typed("word[5]")));
    let second = [vec![], vec![5], vec![]];
    assert_eq!(stood(&f), second);
    // The commit goes back and forward beneath the new step. The draft is what the solver works on.
    let head = f.layer.revision().digest.clone();
    go(&mut f, Direction::Undo);
    assert_eq!((stood(&f), f.layer.just_committed()), (second.clone(), None));
    go(&mut f, Direction::Redo);
    assert_eq!((stood(&f), f.layer.just_committed()), (second.clone(), None));
    assert_eq!(f.layer.revision().digest, head);
    // Without its commit the draft goes back to the steps of that commit, and forward again.
    go(&mut f, Direction::Undo);
    f.step(Direction::Undo);
    assert_eq!(stood(&f), first);
    f.step(Direction::Redo);
    assert_eq!(stood(&f), second);
    // With it, to an empty draft: its steps are on the puzzle.
    go(&mut f, Direction::Redo);
    f.step(Direction::Undo);
    assert_eq!((stood(&f), f.layer.just_committed()), (NONE, Some(2)));
    // A step of the commit that was taken back since is in the draft no more, and what is left is not what was committed.
    f.step(Direction::Undo);
    assert_eq!((stood(&f), f.layer.just_committed()), (NONE, None));
    f.refused(EDIT, take_back(), code::NAMED_OBJECT_INVALID);
    go(&mut f, Direction::Undo);
    assert_eq!(stood(&f), [vec![2], vec![], vec![]]);
    f.step(Direction::Redo);
    assert_eq!(stood(&f), first);
    go(&mut f, Direction::Redo);
    assert_eq!((stood(&f), f.layer.just_committed()), (NONE, Some(2)));
}

/// Never: the press undoes something, brings back a step that was not in the commit, or a second one doubles the steps.
#[test]
fn take_back_puts_the_same_steps_into_the_draft_again() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.refused(EDIT, take_back(), code::NAMED_OBJECT_INVALID);
    f.write(EDIT, edit("Prepare", typed("word[2]")));
    f.write(EDIT, edit("Core", typed("word[3]")));
    commit(&mut f, &mut frames);
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.refused(EDIT, take_back(), code::NAMED_OBJECT_INVALID);
    commit(&mut f, &mut frames);
    let (head, only) = (f.layer.revision().digest.clone(), [vec![], vec![4], vec![]]);
    for _ in 0..2 {
        taken_back(&mut f);
        assert_eq!((draft(&f), f.layer.just_committed()), (only.clone(), None));
        assert_eq!(f.layer.revision().digest, head, "nothing is undone");
        f.refused(EDIT, take_back(), code::NAMED_OBJECT_INVALID);
        let restored = reopen(f.layer.store().clone()).unwrap();
        assert!(restored.recovery().is_none());
        assert_eq!(restored.current_draft().unwrap(), only);
        f.step(Direction::Undo);
        assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(1)));
    }
    f.step(Direction::Redo);
    f.write(EDIT, edit("Prepare", typed("word[6]")));
    assert_eq!(draft(&f), [vec![6], vec![4], vec![]]);
    commit(&mut f, &mut frames);
    taken_back(&mut f);
    assert_eq!(draft(&f), [vec![6], vec![4], vec![]]);
    f.layer = reopen(f.layer.store().clone()).unwrap();
    assert_eq!(draft(&f), [vec![6], vec![4], vec![]]);
}

/// Never: the steps of an older solve that committed its draft twice stand in the draft after the second commit, as if they
/// still had to be done. There the phases kept their steps, so the second word had those of the first one again. This build
/// commits that word only as a typed one, and the journal has the same transaction for both.
#[test]
fn an_older_solve_that_committed_its_standing_draft_twice_has_none_of_it_left() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Prepare", typed("word[2]")));
    f.write(EDIT, edit("Core", typed("word[3]")));
    commit(&mut f, &mut frames);
    f.write(EDIT, edit("Core", typed("word[3, 5]")));
    let core = [vec![], vec![3, 5], vec![]];
    assert_eq!(draft(&f), core);
    let whole = json::parse(br#"{"draft": {"recipe": [{"kind": "word", "moves": [2, 3, 5]}]}}"#).unwrap();
    commit_of(&mut f, &mut frames, whole);
    let restored = reopen(f.layer.store().clone()).unwrap();
    assert!(restored.recovery().is_none());
    assert_eq!((draft(&f), restored.current_draft().unwrap()), (NONE, NONE));
    // Each step back has the draft as it stood there. In that build the steps stand among the moves.
    let mut old = f.layer.store().clone();
    old.log.iter_mut().for_each(|action| action.history = None);
    f.layer = reopen(old).unwrap();
    assert!(f.layer.recovery().is_none() && f.layer.desk_hint(Direction::Undo).is_none());
    for before in [core, NONE, [vec![2], vec![3], vec![]]] {
        go(&mut f, Direction::Undo);
        let restored = reopen(f.layer.store().clone()).unwrap();
        assert_eq!((draft(&f), restored.current_draft().unwrap()), (before.clone(), before));
    }
    for after in [NONE, [vec![], vec![3, 5], vec![]], NONE] {
        go(&mut f, Direction::Redo);
        assert_eq!(draft(&f), after);
    }
}

/// Never: a solve from before the draft was emptied does not open any more. There a turn went behind the committed ones.
#[test]
fn an_older_solve_that_went_on_from_a_committed_draft_still_opens() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(APPEND, turn(2));
    commit(&mut f, &mut frames);
    f.write(APPEND, turn(5));
    assert_eq!(draft(&f)[1], retained(5));
    let mut old = f.layer.store().clone();
    let first = old.log[0].record.as_ref().unwrap().value.as_ref().unwrap().payload.get("parts").unwrap().clone();
    let last = old.log.last_mut().unwrap().record.as_mut().unwrap();
    let value = last.value.as_mut().unwrap();
    let parts = |payload: &Value| payload.get("parts").unwrap().as_array().unwrap().to_vec();
    let all = [first.as_array().unwrap().to_vec(), parts(&value.payload)].concat();
    value.payload = json::object([("parts", Value::Array(all))]);
    value.provenance = format!("{APPEND}/{CORE}/{}", c600_command::digest(&value.payload));
    let restored = reopen(old).unwrap();
    assert!(restored.recovery().is_none());
    assert_eq!(restored.current_draft().unwrap()[1], [retained(2), retained(5)].concat());
}

/// ADR round, P1: the window previews a row of kept turns and the loose one by letters, and knows a turn by its item of the
/// menu. The letters of the eleven are the same at every cap, but for the cap's own two generators, and so is the item that
/// undoes another one: StepsHost.cs holds both tables.
#[test]
fn the_letters_and_the_undoing_of_a_turn_are_the_same_at_every_cap() {
    let (_, context, menu) = model();
    let menu = Menu::from_record(context, menu).unwrap();
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/looklab/app/Chrome/Model/StepsHost.cs"),
    )
    .unwrap();
    let mut words: Vec<String> = Vec::new();
    for cap in 0..600_u32 {
        let turns: Vec<String> = (1..12)
            .map(|index| {
                let at = Binding { cap, ..item(index) };
                let resolved = rotation::resolve(context, Some(&menu), &at).unwrap();
                let word = rotation::retained_word(context, &resolved).unwrap();
                let own = |l: &i64| (l.signum() * (l.abs() - 2 * i64::from(cap))).to_string();
                format!("({index}, new[] {{ {} }})", word.iter().map(own).collect::<Vec<_>>().join(", "))
            })
            .collect();
        if words.is_empty() {
            words = turns.clone();
        }
        assert_eq!(turns, words, "cap {cap}");
    }
    let mut undoes: Vec<usize> = Vec::new();
    for cap in [0, 58, 91, 150, 599] {
        let twists = menu.for_cap(context, cap).unwrap();
        let of = |item: usize| {
            let back = c600_jumble::q5::transpose(&twists[item].matrix);
            twists.iter().position(|twist| *twist.matrix == back).unwrap()
        };
        let here: Vec<usize> = (1..60).map(of).collect();
        if undoes.is_empty() {
            undoes = here.clone();
        }
        assert_eq!(here, undoes, "cap {cap}");
    }
    let undoes = undoes.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    println!("{}\n{undoes}", words.join(", "));
    for word in &words {
        assert!(source.contains(word.as_str()), "{word} is not in the window's table");
    }
    assert!(source.contains(&format!("{{ {undoes} }}")), "the window's table of the undoing items is another one");
}

// ----- ADR round, P1: back follows there, and the whole row at once -----

const CLEANUP: &str = "solving/draft/cleanup";
const FROM_PREPARE: &str = "operation.cleanup.from_prepare";

fn into(phase: &str, mut args: Value) -> Value {
    if let Value::Object(fields) = &mut args {
        fields.insert("phase".into(), text(phase));
    }
    args
}

fn back() -> Value {
    json::object([("draft", c600_command::solving::draft_ref())])
}

fn undoes(letters: &[i64]) -> Vec<i64> {
    letters.iter().rev().map(|letter| -letter).collect()
}

/// The word of `operation.phase.edit` that is the whole row, read at the workspace count that stands now.
fn row(f: &Fixture, there: &str, act: &str) -> Value {
    let word = format!(r#"{{"row": {{"there": {there}, "act": {act}}}, "of": {}}}"#, f.layer.revision().workspace);
    edit("Core", json::parse(word.as_bytes()).unwrap())
}

impl Fixture {
    /// One act of the second history that may write several phases: one action, one step, and the same draft at a reopen.
    fn act(&mut self, name: &str, args: Value) {
        let (log, before, digest) = (self.layer.store().log.len(), draft(self), self.layer.revision().digest.clone());
        let answer = self.call(name, args);
        assert!(matches!(answer.status, Status::Completed(_)), "{name}: {:?}", answer.status);
        assert_eq!(self.layer.store().log.len(), log + 1, "{name} is one action");
        let after = draft(self);
        self.step(Direction::Undo);
        assert_eq!(draft(self), before, "{name}: one step back");
        self.step(Direction::Redo);
        assert_eq!(draft(self), after, "{name}: one step forward");
        assert_eq!(self.layer.revision().digest, digest);
        let restored = reopen(self.layer.store().clone()).unwrap();
        assert_eq!(restored.recovery(), None, "{name}");
        assert_eq!(restored.records(), self.layer.records());
    }

    fn with_macros() -> Fixture {
        let mut f = fixture();
        f.layer.set_provenance(Box::new(Keeper));
        for (name, word) in [("cycle", "[1, -4, 3]"), ("other", "[9, 5]")] {
            let args = format!(
                r#"{{"confirm": true, "name": "{name}", "word": {{"recipe": [{{"kind": "word", "moves": {word}}}]}}}}"#
            );
            f.write("macro.save", json::parse(args.as_bytes()).unwrap());
        }
        f
    }
}

/// The reader of a host that keeps what the solver writes: a macro and a step that names one get their block from it.
struct Keeper;

impl Provenance for Keeper {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    /// The block of a word that the solver wrote, over the blocks `parts`, in FP.17's nine fields.
    fn assemble(&self, _: &str, _: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let part = |part: &String| {
            let digest = c600_digest::sha256_hex(part.as_bytes());
            json::object([("role", text("content")), ("sha256", text(&digest))])
        };
        let block = json::object([
            ("author", text("own")),
            ("block", Value::Int(1)),
            ("declassified", Value::Array(vec![])),
            ("depends", json::object([("read_state", text("no"))])),
            ("legacy", Value::Null),
            ("parts", Value::Array(parts.iter().map(part).collect())),
            ("pick", Value::Null),
            ("producer", json::object([("kind", text("manual"))])),
            ("profile", text("none")),
        ]);
        Ok(block.canonical() + "\n")
    }
}

const CYCLE: &str = r#"{"macro": {"record": "macro/cycle", "version": 1}}"#;

fn cycle(phase: &str) -> Value {
    into(phase, json::parse(CYCLE.as_bytes()).unwrap())
}

/// Never: "back" is anything but what undoes "there", not for one action, whichever row changes "there" and whatever stands
/// in it. A kill after any action of the journal leaves a draft of which that is true, too.
#[test]
fn back_follows_there_under_every_row_that_writes_it() {
    let mut f = Fixture::with_macros();
    f.write(APPEND, into("Prepare", turn(2)));
    f.write(APPEND, into("Prepare", turn(10)));
    f.write(APPEND, turn(5));
    f.write(FROM_PREPARE, back());
    let start = f.layer.store().log.len();
    let follows = |f: &Fixture| {
        let [there, act, back] = draft(f);
        assert_eq!((back, act), (undoes(&there), retained(5)));
        there
    };
    assert_eq!(follows(&f), [retained(2), retained(10)].concat());
    f.act(APPEND, into("Prepare", turn(7)));
    assert_eq!(follows(&f), [retained(2), retained(10), retained(7)].concat());
    f.act("macro.add", cycle("Prepare"));
    assert_eq!(follows(&f), [retained(2), retained(10), retained(7), vec![1, -4, 3]].concat());
    // The macro is named in "back" by the same pin, played backwards.
    let first = f.layer.record(CLEANUP).unwrap().payload.get("parts").unwrap().as_array().unwrap()[0].clone();
    assert_eq!((first.get("record"), first.get("inverse")), (Some(&text("macro/cycle")), Some(&Value::Bool(true))));
    // Written twice it is the same word, and the solve opens with it.
    for _ in 0..2 {
        f.act(EDIT, edit("Prepare", typed("word[8, -2]")));
        assert_eq!(follows(&f), vec![8, -2]);
    }
    f.act("macro.replace", cycle("Prepare"));
    assert_eq!(follows(&f), vec![1, -4, 3]);
    f.act(EDIT, edit("Prepare", typed("word[]")));
    assert_eq!(follows(&f), vec![]);
    // Nothing undoes nothing, so an empty bracket is none, and a new "there" has no "back" of its own.
    f.write(APPEND, into("Prepare", turn(2)));
    assert_eq!(draft(&f), [retained(2), retained(5), vec![]]);
    let store = f.layer.store().clone();
    for kept in start..store.log.len() {
        let mut killed = store.clone();
        killed.log.truncate(kept);
        let mut restored = reopen(killed).unwrap();
        assert_eq!(restored.recovery(), None, "{kept} actions");
        restored.set_provenance(Box::new(Keeper));
        follows(&Fixture { layer: restored, shell: Shell::new(Secret::fixed(SECRET), "shell") });
    }
}

/// An older draft, or one whose "back" the solver wrote: it is theirs, and no row changes it beside another phase.
#[test]
fn a_back_that_does_not_undo_there_stays_as_it_is() {
    for cleanup in ["word[]", "word[9]", "word[-10, 2]"] {
        let mut f = fixture();
        f.write(EDIT, edit("Prepare", typed("word[2, 10]")));
        if cleanup != "word[]" {
            f.write(EDIT, edit("Cleanup", typed(cleanup)));
        }
        let was = draft(&f)[2].clone();
        f.write(APPEND, into("Prepare", turn(7)));
        f.write(EDIT, edit("Prepare", typed("word[4]")));
        assert_eq!(draft(&f), [vec![4], vec![], was], "{cleanup}");
    }
    // Neither a row of another phase nor the row that made it writes "back" twice.
    let mut f = fixture();
    f.write(APPEND, into("Prepare", turn(2)));
    f.write(FROM_PREPARE, back());
    f.write(APPEND, turn(5));
    f.write(APPEND, into("Cleanup", turn(5)));
    f.write(APPEND, into("Prepare", turn(7)));
    assert_eq!(draft(&f)[2], [undoes(&retained(2)), retained(5)].concat());
}

/// The bracket with the mouse: each step of "there" is moved, changed and taken out at every place, and "back" is right each
/// time. What stands keeps its pin and its direction, and both histories stay apart.
#[test]
fn the_whole_row_is_written_in_one_act() {
    let mut f = Fixture::with_macros();
    f.write(APPEND, turn(2));
    f.write("macro.add", cycle("Core"));
    f.write(APPEND, turn(10));
    f.write(APPEND, turn(5));
    let steps = [retained(2), vec![1, -4, 3], retained(10), retained(5)];
    let bracket = |there: &[&Vec<i64>], act: &[&Vec<i64>]| {
        let word = |steps: &[&Vec<i64>]| steps.iter().flat_map(|step| step.iter().copied()).collect::<Vec<i64>>();
        [word(there), word(act), undoes(&word(there))]
    };
    let args = row(&f, "[0, 1, 2]", "[3]");
    f.act(EDIT, args);
    assert_eq!(draft(&f), bracket(&[&steps[0], &steps[1], &steps[2]], &[&steps[3]]));
    // The places go on through "act", which has one step here, and "back".
    for (there, act, want) in [
        ("[1, 0, 2]", "[3]", bracket(&[&steps[1], &steps[0], &steps[2]], &[&steps[3]])),
        ("[0, 2, 1]", "[3]", bracket(&[&steps[1], &steps[2], &steps[0]], &[&steps[3]])),
        (r#"[0, {"letters": [4]}, 2]"#, "[3]", bracket(&[&steps[1], &vec![4], &steps[0]], &[&steps[3]])),
        ("[0, 2]", "[3]", bracket(&[&steps[1], &steps[0]], &[&steps[3]])),
        ("[1]", "[2, 0]", bracket(&[&steps[0]], &[&steps[3], &steps[1]])),
        (
            r#"[0, {"macro": {"record": "macro/other", "version": 1}}]"#,
            "[1]",
            bracket(&[&steps[0], &vec![9, 5]], &[&steps[3]]),
        ),
        // The bracket is opened: what stood in "back" stands on, played backwards.
        (
            "[]",
            "[0, 1, 2, 3, 4]",
            [vec![], [retained(2), vec![9, 5], retained(5), vec![-5, -9], undoes(&retained(2))].concat(), vec![]],
        ),
        // A step played backwards comes into "there", and "back" plays it forwards again.
        ("[3]", "[0]", [vec![-5, -9], retained(2), vec![9, 5]]),
        ("[]", "[]", [vec![], vec![], vec![]]),
    ] {
        let args = row(&f, there, act);
        f.act(EDIT, args);
        assert_eq!(draft(&f), want, "{there} {act}");
    }
    // It is made as the one word that it is.
    let args = row(&f, r#"[{"letters": [2]}]"#, r#"[{"letters": [7, 9]}, {"letters": [-7]}]"#);
    f.act(EDIT, args);
    let mut frames = c600_command::HeadlessFrames::new();
    commit(&mut f, &mut frames);
    assert_eq!(draft(&f), NONE);
    assert_eq!(f.layer.just_committed(), Some(5));
    let whole = reopen(f.layer.store().clone()).unwrap();
    assert_eq!((whole.recovery(), whole.just_committed()), (None, None));
    f.act(EDIT, take_back());
    assert_eq!(draft(&f), [vec![2], vec![7, 9, -7], vec![-2]]);
    // Since the commit nothing of it stands, so no place names a step of before.
    commit(&mut f, &mut frames);
    let args = row(&f, "[0]", "[]");
    f.refused(EDIT, args, code::ARGUMENT_FORM);
}

/// Never: half a row, a row on steps that the window did not see, or a step that is not the solver's.
#[test]
fn a_row_that_does_not_read_changes_nothing() {
    let mut f = Fixture::with_macros();
    f.write(APPEND, turn(2));
    let old = row(&f, "[]", "[]");
    f.write(APPEND, turn(5));
    f.refused(EDIT, old, code::REVISION_CHANGED);
    let gone = r#"[{"macro": {"record": "macro/none", "version": 1}}]"#;
    for (there, act) in [
        ("[2]", "[]"),
        ("[-1]", "[]"),
        ("[0]", r#"[{"letters": []}]"#),
        ("[0]", r#"["word"]"#),
        ("0", "[]"),
        ("[0]", "null"),
        ("[0]", r#"[{"letters": [2], "scramble": {}}]"#),
        ("[0]", r#"[{"letters": [2], "way": {}}]"#),
        ("[0]", r#"[{"record": "macro/cycle", "version": 1, "digest": "x", "inverse": true}]"#),
        ("[0]", r#"[{"macro": {"record": "macro/cycle", "version": 1}, "inverse": true}]"#),
    ] {
        let args = row(&f, there, act);
        f.refused(EDIT, args, code::ARGUMENT_FORM);
    }
    let args = row(&f, "[0]", gone);
    let answer = f.call(EDIT, args);
    assert!(answer.status.code().is_some(), "a macro that is not there");
    // A turn that the kernel does not have, and a row that stands like that already.
    for (there, act) in [("[0]", r#"[{"letters": [1201]}]"#), ("[]", "[0, 1]")] {
        let (args, log) = (row(&f, there, act), f.layer.store().log.len());
        assert!(f.call(EDIT, args).status.code().is_some(), "{there} {act}");
        assert_eq!(f.layer.store().log.len(), log);
    }
    assert_eq!(draft(&f), [vec![], [retained(2), retained(5)].concat(), vec![]]);
    // A scramble stays apart: it is thrown away as a whole, and no step of it is taken.
    let mut f = fixture();
    let args = json::parse(br#"{"length": 4, "phase": "Core", "seed": 7}"#).unwrap();
    f.act("session.scramble", args);
    for (there, act) in [("[0]", "[]"), ("[]", r#"[0, {"letters": [2]}]"#), ("[]", r#"[{"letters": [2]}]"#)] {
        let args = row(&f, there, act);
        f.refused(EDIT, args, code::NAMED_OBJECT_INVALID);
    }
    let args = row(&f, "[]", "[]");
    f.act(EDIT, args);
    assert_eq!(draft(&f), NONE);
}

/// Two macros that were saved anew since: each can be taken out alone, and the solve opens again with the other.
#[test]
fn a_step_whose_macro_changed_can_be_taken_out() {
    let mut f = Fixture::with_macros();
    f.write("macro.add", cycle("Core"));
    f.write("macro.add", into("Core", json::parse(br#"{"macro": {"record": "macro/other", "version": 1}}"#).unwrap()));
    f.write(APPEND, turn(2));
    for name in ["cycle", "other"] {
        let args = format!(
            r#"{{"confirm": true, "name": "{name}", "word": {{"recipe": [{{"kind": "word", "moves": [6]}}]}}}}"#
        );
        f.write("macro.save", json::parse(args.as_bytes()).unwrap());
    }
    f.refused("operation.preview", preview(), code::REVISION_CHANGED);
    for (act, left) in [("[1, 2]", 2), ("[1]", 1)] {
        let args = row(&f, "[]", act);
        let answer = f.call(EDIT, args);
        assert_eq!(answer.status.code(), None, "{:?}", answer.status);
        assert_eq!(f.layer.record(CORE).unwrap().payload.get("parts").unwrap().as_array().unwrap().len(), left);
        assert_eq!(reopen(f.layer.store().clone()).unwrap().recovery(), None);
    }
    assert_eq!(draft(&f)[1], retained(2));
}

/// A journal of a build before "back" followed: there Prepare was written alone, and it opens with what that build left.
#[test]
fn an_older_solve_that_wrote_there_alone_still_opens() {
    let mut f = fixture();
    f.write(APPEND, into("Prepare", turn(2)));
    f.write(FROM_PREPARE, back());
    f.act(APPEND, into("Prepare", turn(7)));
    let mut old = f.layer.store().clone();
    old.log.truncate(3);
    let last = old.log.last_mut().unwrap();
    last.record = last.records.pop();
    last.records.clear();
    (last.kind, last.job, last.result) = (TransactionKind::Record, None, None);
    let restored = reopen(old).unwrap();
    assert_eq!(restored.recovery(), None);
    assert_eq!(restored.current_draft().unwrap(), [[retained(2), retained(7)].concat(), vec![], undoes(&retained(2))]);
}

/// Never: a journal gives the draft what no press writes.
#[test]
fn a_damaged_act_of_several_phases_is_not_admitted() {
    let mut f = Fixture::with_macros();
    f.write(APPEND, into("Prepare", turn(2)));
    f.write("macro.add", cycle("Core"));
    f.write(FROM_PREPARE, back());
    f.act(APPEND, into("Prepare", turn(7)));
    let follow = f.layer.store().log.len() - 3;
    let args = row(&f, "[1, 0]", "[2]");
    f.act(EDIT, args);
    let store = f.layer.store().clone();
    let whole = store.log.len() - 3;
    assert_eq!((store.log[follow].records.len(), store.log[whole].records.len()), (2, 2));
    let sealed = |tx: &mut c600_command::Transaction| {
        for write in &mut tx.records {
            let value = write.value.as_mut().unwrap();
            value.provenance = format!("{}/{}/{}", tx.row, write.name, c600_command::digest(&value.payload));
        }
        let payload = |write: &c600_command::RecordWrite| write.value.as_ref().unwrap().payload.clone();
        tx.result = Some(c600_command::digest(&Value::Array(tx.records.iter().map(payload).collect())));
    };
    let parts = |list: &str| json::parse(format!(r#"{{"parts": {list}}}"#).as_bytes()).unwrap();
    let mut undamaged = store.clone();
    [follow, whole].into_iter().for_each(|at| sealed(&mut undamaged.log[at]));
    assert_eq!(reopen(undamaged).unwrap().recovery(), None, "the damage itself is what is refused");
    for at in [follow, whole] {
        for change in 0..10 {
            let mut bad = store.clone();
            bad.log.truncate(at + 1);
            let tx = &mut bad.log[at];
            let mut set = |n: usize, list: &str| tx.records[n].value.as_mut().unwrap().payload = parts(list);
            match change {
                // "Back" is another word, or missing; "there" has a scramble, or a macro played backwards that stood nowhere.
                0 => set(0, r#"[{"letters": [9]}]"#),
                1 => set(0, "[]"),
                2 => set(1, r#"[{"letters": [9], "scramble": {"length": 1, "seed": 1, "version": 1}}]"#),
                3 => {
                    let pin =
                        c600_command::RecordRead::of("macro/cycle", f.layer.records().get("macro/cycle")).to_json();
                    let Value::Object(mut there) = pin.clone() else { unreachable!() };
                    there.insert("inverse".into(), Value::Bool(true));
                    tx.records[1].value.as_mut().unwrap().payload =
                        json::object([("parts", Value::Array(vec![Value::Object(there)]))]);
                    tx.records[0].value.as_mut().unwrap().payload = json::object([("parts", Value::Array(vec![pin]))]);
                }
                4 => tx.records[0].name = CORE.into(),
                5 => tx.records.swap(0, 1),
                6 => tx.row = "macro.replace".into(),
                7 => tx.caller = Caller::Runtime { run: "run".into() },
                8 => tx.confirm = true,
                _ => tx.records[1].name = "ordinary".into(),
            }
            sealed(tx);
            let opened = reopen(bad).unwrap();
            assert_eq!(
                opened.recovery().map(|error| error.code),
                Some(code::UNADMITTED_JOURNAL_ACTION),
                "{at} {change}"
            );
        }
    }
}

const MAKING: &str = "solving/draft/making";

/// The word of `operation.phase.edit` that says, before the commit, how many turns of the draft it will make.
fn making(f: &Fixture, take: i64) -> Value {
    let word = format!(r#"{{"making": {{"take": {take}}}, "of": {}}}"#, f.layer.revision().workspace);
    edit("Core", json::parse(word.as_bytes()).unwrap())
}

/// Says it: one record, which is no step of the desk.
fn say(f: &mut Fixture, take: i64) {
    let back = |f: &Fixture| f.layer.desk_hint(Direction::Undo).map(|hint| hint.target);
    let (log, hint, args) = (f.layer.store().log.len(), back(f), making(f, take));
    let answer = f.call(EDIT, args);
    assert!(matches!(answer.status, Status::Completed(_)), "{:?}", answer.status);
    assert_eq!((f.layer.store().log.len(), back(f)), (log + 1, hint));
}

/// Presents the first `take` turns of the draft as the window does: cut from the draft's own preview. Its ID.
fn beginning(f: &mut Fixture, frames: &mut c600_command::HeadlessFrames, take: i64) -> i64 {
    f.layer.set_settle(std::time::Duration::ZERO);
    let mut show = |f: &mut Fixture, word: Value| {
        let Status::Running(id) = f.call("operation.preview", word).status else { panic!("no preview") };
        f.layer.run_jobs();
        frames.present(&mut f.shell, &mut f.layer, id).unwrap();
        f.layer.preview().unwrap().id as i64
    };
    let whole = show(f, preview());
    let part = json::object([("first", Value::Int(take)), ("preview", Value::Int(whole))]);
    show(f, json::object([("draft", json::object([("part", part)]))]))
}

fn execute(f: &mut Fixture, preview: i64) {
    let answer = f.call("operation.execute", json::object([("preview", Value::Int(preview))]));
    assert!(matches!(answer.status, Status::Committed(_)), "{:?}", answer.status);
}

fn begin(f: &mut Fixture, frames: &mut c600_command::HeadlessFrames, take: i64) {
    let shown = beginning(f, frames, take);
    say(f, take);
    execute(f, shown);
}

/// The draft in the solve as a kill after the last action left it: the same as without one.
fn killed(f: &Fixture) -> Vec<Vec<Value>> {
    let parts = |layer: &CommandLayer| layer.draft_phases().map(|phase| phase.parts).to_vec();
    let restored = reopen(f.layer.store().clone()).unwrap();
    assert_eq!(restored.recovery(), None);
    assert_eq!(parts(&restored), parts(&f.layer));
    assert_eq!(restored.revision().digest, f.layer.revision().digest);
    parts(&f.layer)
}

/// Never: steps that are on the puzzle stand in the row as if they were still to be made, or steps that are not are gone
/// from it, wherever the program is killed: before the commit of a beginning, after it, or after the next change of the row.
#[test]
fn a_kill_around_the_commit_of_a_beginning_leaves_the_whole_row_or_the_rest_of_it() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Core", typed("word[3, 4]")));
    f.write(APPEND, into("Core", turn(1)));
    f.write(APPEND, into("Core", turn(2)));
    let (whole, start) = (killed(&f), f.layer.revision().digest.clone());
    let letter = |n: i64| json::object([("letters", Value::Array(vec![Value::Int(n)]))]);
    let rest = vec![vec![], vec![letter(4), whole[1][1].clone(), whole[1][2].clone()], vec![]];

    let shown = beginning(&mut f, &mut frames, 1);
    say(&mut f, 1);
    assert_eq!(killed(&f), whole, "said, and nothing is made");
    execute(&mut f, shown);
    assert_eq!(killed(&f), rest, "made, and nothing was written since");
    assert_eq!(f.layer.just_committed(), None, "the row still has steps");
    let args = row(&f, "[]", "[2, 1]");
    let answer = f.call(EDIT, args);
    assert!(matches!(answer.status, Status::Completed(_)), "{:?}", answer.status);
    assert_eq!(killed(&f), vec![vec![], vec![whole[1][2].clone(), whole[1][1].clone()], vec![]], "and changed since");

    // A step back of the desk never brings the made steps again; a step back of the puzzle brings the row that stood then.
    f.step(Direction::Undo);
    assert_eq!(killed(&f), rest);
    go(&mut f, Direction::Undo);
    assert_eq!((killed(&f), &f.layer.revision().digest), (whole.clone(), &start));
    go(&mut f, Direction::Redo);
    assert_eq!(killed(&f), rest);
    f.step(Direction::Undo);
    assert_eq!(killed(&f), rest, "the step that is taken back is one of the made row");

    // The rest is made as any row is, in parts or whole.
    begin(&mut f, &mut frames, 1);
    assert_eq!(killed(&f), vec![vec![], rest[1][1..].to_vec(), vec![]]);
    commit(&mut f, &mut frames);
    assert_eq!((killed(&f), f.layer.just_committed()), (vec![vec![]; 3], Some(retained(1).len() + retained(2).len())));
}

/// Never: what follows a beginning is made in another order than the row had it, or a macro that was made in part counts as
/// that macro.
#[test]
fn what_a_beginning_leaves_of_a_bracket_and_of_a_macro() {
    let (mut f, mut frames) = (Fixture::with_macros(), c600_command::HeadlessFrames::new());
    f.write(APPEND, into("Prepare", turn(1)));
    f.write("macro.add", cycle("Core"));
    f.write(APPEND, into("Core", turn(2)));
    f.write(FROM_PREPARE, back());
    let [there, act, back] = <[_; 3]>::try_from(killed(&f)).unwrap();
    let all = draft(&f).concat();
    for (take, left) in [
        (1, [act.clone(), back.clone()].concat()),
        (2, [parsed(r#"[{"letters": [-4]}, {"letters": [3]}]"#), act[1..].to_vec(), back.clone()].concat()),
        (4, [act[1..].to_vec(), back.clone()].concat()),
    ] {
        begin(&mut f, &mut frames, take);
        assert_eq!(killed(&f), vec![vec![], left, vec![]], "{take}");
        assert_eq!(draft(&f).concat(), all[take as usize..], "{take}");
        // A step that goes to another phase of the record leaves the rest where it is.
        f.write(APPEND, into("Prepare", turn(7)));
        assert_eq!(draft(&f), [retained(7), all[take as usize..].to_vec(), vec![]], "{take}");
        killed(&f);
        f.step(Direction::Undo);
        go(&mut f, Direction::Undo);
        assert_eq!(killed(&f), vec![there.clone(), act.clone(), back.clone()], "{take}");
    }
}

fn parsed(list: &str) -> Vec<Value> {
    json::parse(list.as_bytes()).unwrap().as_array().unwrap().to_vec()
}

/// Never: a commit that is not the beginning that the solver said takes steps out of the row.
#[test]
fn only_the_beginning_that_was_said_leaves_the_row() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Core", typed("word[1, 1, 2]")));
    let whole = killed(&f);
    // Nobody said it.
    let shown = beginning(&mut f, &mut frames, 1);
    execute(&mut f, shown);
    assert_eq!(killed(&f), whole);
    // It was said, and other turns were made; and what was said then is of a state that is past.
    say(&mut f, 2);
    commit_of(&mut f, &mut frames, json::parse(br#"{"draft": {"recipe": [{"kind": "word", "moves": [1]}]}}"#).unwrap());
    assert_eq!(killed(&f), whole);
    let shown = beginning(&mut f, &mut frames, 2);
    execute(&mut f, shown);
    assert_eq!(killed(&f), whole);
    // The row was changed after it was said, so that it begins with other turns.
    let shown = beginning(&mut f, &mut frames, 1);
    say(&mut f, 1);
    f.write(EDIT, edit("Core", typed("word[2, 1]")));
    let after = killed(&f);
    f.refused("operation.execute", json::object([("preview", Value::Int(shown))]), code::REVISION_CHANGED);
    assert_eq!(killed(&f), after);
    // The records still hold the turns that were made. The same word from elsewhere is none of the row's, which keeps its rest.
    begin(&mut f, &mut frames, 1);
    let rest = killed(&f);
    assert_eq!(draft(&f).concat(), [1]);
    commit_of(&mut f, &mut frames, json::parse(br#"{"draft": {"recipe": [{"kind": "word", "moves": [2, 1]}]}}"#).unwrap());
    assert_eq!(killed(&f), rest);
}

/// The press "Last row", which names `phase`.
fn again(phase: &str) -> Value {
    edit(phase, reference("solving/draft"))
}

/// The letters `from` to `to`, as the solver types them.
fn run(from: i64, to: i64) -> Value {
    let letters: Vec<String> = (from..=to).map(|letter| letter.to_string()).collect();
    typed(&format!("word[{}]", letters.join(", ")))
}

/// Never: turns that were made with a beginning of the row stand in the row again, are shown or are made a second time when
/// the solver asks for the row that was made last, wherever the row stood and whichever phase the press names; or a press
/// that is refused changes the row.
#[test]
fn the_row_that_is_asked_for_again_has_no_turn_of_a_beginning() {
    let cases: [(&str, &[(&str, i64, i64)], &[i64], i64); 6] = [
        ("Prepare", &[("Core", 1, 12)], &[5], 6),
        ("Core", &[("Core", 1, 12)], &[5], 6),
        ("Cleanup", &[("Core", 1, 12)], &[5], 6),
        ("Prepare", &[("Prepare", 1, 12)], &[5], 6),
        ("Prepare", &[("Prepare", 1, 2), ("Core", 3, 10), ("Cleanup", 11, 12)], &[5], 6),
        ("Prepare", &[("Core", 1, 12)], &[5, 3], 9),
    ];
    for (phase, row, beginnings, first) in cases {
        let case = format!("{phase}, {row:?}, {beginnings:?}");
        let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
        row.iter().for_each(|&(phase, from, to)| f.write(EDIT, edit(phase, run(from, to))));
        beginnings.iter().for_each(|&take| begin(&mut f, &mut frames, take));
        let left = [vec![], (first..=12).collect::<Vec<i64>>(), vec![]];
        assert_eq!(draft(&f), left, "{case}");
        let rest = killed(&f);
        f.refused(EDIT, again(phase), code::NAMED_OBJECT_INVALID);
        assert_eq!(killed(&f), rest, "{case}: a refusal changes nothing");
        commit(&mut f, &mut frames);
        let made = f.layer.store().log.last().unwrap().literal.clone();
        for _ in 0..2 {
            assert_eq!((draft(&f), f.layer.just_committed()), (NONE, Some(left[1].len())), "{case}");
            f.act(EDIT, again(phase));
            assert_eq!((killed(&f), draft(&f)), (rest.clone(), left.clone()), "{case}");
            f.refused(EDIT, again(phase), code::NAMED_OBJECT_INVALID);
            commit(&mut f, &mut frames);
            assert_eq!(f.layer.store().log.last().unwrap().literal, made, "{case}: other turns are made");
        }
    }
}

/// Never: a step that the solver put before what a beginning left is lost when they ask for the row again, or the way back of
/// either history then brings turns into the row that are on the puzzle.
#[test]
fn the_row_that_is_asked_for_again_keeps_the_steps_that_came_after_a_beginning() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Prepare", run(1, 2)));
    f.write(EDIT, edit("Core", run(3, 12)));
    let whole = killed(&f);
    begin(&mut f, &mut frames, 5);
    let rest = killed(&f);
    f.write(APPEND, into("Prepare", turn(7)));
    let row = killed(&f);
    assert_eq!(draft(&f), [retained(7), (6..=12).collect(), vec![]]);
    commit(&mut f, &mut frames);
    f.act(EDIT, again("Prepare"));
    assert_eq!(killed(&f), row);
    // The row that was asked for stays what it is while its commits go back. Without it, the row is what each of them left.
    go(&mut f, Direction::Undo);
    assert_eq!(killed(&f), row);
    f.step(Direction::Undo);
    assert_eq!(killed(&f), row);
    f.step(Direction::Undo);
    assert_eq!(killed(&f), rest);
    go(&mut f, Direction::Undo);
    assert_eq!(killed(&f), whole);
}

/// Never: a solve in which an older build took the whole record back, with the turns of the beginning, does not open any
/// more; or a journal takes back what no press wrote.
#[test]
fn a_row_that_was_taken_back_opens_as_it_was_written() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Core", run(1, 12)));
    begin(&mut f, &mut frames, 5);
    commit(&mut f, &mut frames);
    taken_back(&mut f);
    let store = f.layer.store().clone();
    let written = |name: &str, letters: std::ops::RangeInclusive<i64>| {
        let mut old = store.clone();
        let write = old.log.last_mut().unwrap().record.as_mut().unwrap();
        let word = json::object([("letters", Value::Array(letters.map(Value::Int).collect()))]);
        let items = if word.get("letters").unwrap().as_array().unwrap().is_empty() { vec![] } else { vec![word] };
        let payload = json::object([("parts", Value::Array(items))]);
        let provenance = format!("{EDIT}/solving/draft/{}", c600_command::digest(&payload));
        write.name = name.to_owned();
        write.value = Some(c600_command::RecordValue { payload, provenance });
        reopen(old).unwrap()
    };
    // The older build wrote the record of the phase that the press named as it was. There the solver took the made turns out.
    for (name, letters) in [("solving/draft/prepare", 1..=0), (CORE, 1..=12)] {
        let old = written(name, letters);
        assert_eq!(old.recovery(), None, "{name}");
        assert_eq!(old.current_draft().unwrap(), [vec![], (1..=12).collect(), vec![]], "{name}");
        let mut f = Fixture { layer: old, shell: Shell::new(Secret::fixed(SECRET), "again") };
        let left: Vec<String> = (6..=12).map(|letter| format!(r#"{{"letters": [{letter}]}}"#)).collect();
        let args = row(&f, "[]", &format!("[{}]", left.join(", ")));
        f.act(EDIT, args);
        assert_eq!(draft(&f), [vec![], (6..=12).collect(), vec![]], "{name}");
    }
    for (name, letters) in [(CORE, 6..=12), (CORE, 5..=12), (CORE, 1..=0), ("solving/draft/prepare", 6..=12)] {
        let recovery = written(name, letters.clone()).recovery().map(|error| error.code);
        assert_eq!(recovery, Some(code::UNADMITTED_JOURNAL_ACTION), "{name} {letters:?}");
    }
}

/// Never: what is said of a row that the solver does not see, or of no beginning of it, is written; or the way back of the
/// desk stops at it.
#[test]
fn a_beginning_that_the_row_does_not_have_is_not_said() {
    let mut f = fixture();
    let args = making(&f, 1);
    f.refused(EDIT, args, code::NAMED_OBJECT_INVALID);
    f.write(EDIT, edit("Core", typed("word[1, 2, 3]")));
    let late = making(&f, 1);
    f.write(APPEND, into("Core", turn(2)));
    f.refused(EDIT, late, code::REVISION_CHANGED);
    for take in [-1, 0, 3 + retained(2).len() as i64, i64::MAX] {
        let args = making(&f, take);
        f.refused(EDIT, args, code::NAMED_OBJECT_INVALID);
    }
    for word in [r#"{"making": {"take": 1}}"#, r#"{"making": {"at": 0, "take": 1}, "of": 2}"#, r#"{"making": 1, "of": 2}"#] {
        f.refused(EDIT, edit("Core", json::parse(word.as_bytes()).unwrap()), code::ARGUMENT_FORM);
    }
    f.refused(EDIT, edit("Core", reference(MAKING)), code::NAMED_OBJECT_INVALID);
    say(&mut f, 1);
    // A scramble is made as a whole.
    let mut f = fixture();
    let drawn = f.call("session.scramble", json::parse(br#"{"length": 9, "phase": "Core", "seed": 1}"#).unwrap());
    assert!(matches!(drawn.status, Status::Completed(_)), "{:?}", drawn.status);
    let args = making(&f, 1);
    f.refused(EDIT, args, code::NAMED_OBJECT_INVALID);
}

/// Never: a journal says of the row what no press said.
#[test]
fn a_damaged_mark_of_a_beginning_is_not_admitted() {
    let (mut f, mut frames) = (fixture(), c600_command::HeadlessFrames::new());
    f.write(EDIT, edit("Core", typed("word[1, 2, 3]")));
    begin(&mut f, &mut frames, 1);
    let store = f.layer.store().clone();
    let at = store.log.iter().position(|tx| tx.record.as_ref().is_some_and(|write| write.name == MAKING)).unwrap();
    for change in 0..6 {
        let mut bad = store.clone();
        bad.log.truncate(at + 1);
        let tx = &mut bad.log[at];
        let value = tx.record.as_mut().unwrap().value.as_mut().unwrap();
        let mut set = |said: &str| {
            value.payload = json::parse(said.as_bytes()).unwrap();
            value.provenance = format!("{EDIT}/{MAKING}/{}", c600_command::digest(&value.payload));
        };
        match change {
            0 => set(r#"{"at": 0, "take": 1}"#),
            1 => set(r#"{"at": 1, "take": 1}"#),
            2 => set(r#"{"at": 0, "take": 3}"#),
            3 => set(r#"{"at": 0, "more": 1, "take": 1}"#),
            4 => tx.history = Some(c600_command::Stands::Desk),
            _ => tx.row = APPEND.into(),
        }
        let recovery = reopen(bad).unwrap().recovery().map(|error| error.code);
        let expected = (change > 0).then_some(code::UNADMITTED_JOURNAL_ACTION);
        assert_eq!(recovery, expected, "{change}: the damage itself is what is refused");
    }
}
