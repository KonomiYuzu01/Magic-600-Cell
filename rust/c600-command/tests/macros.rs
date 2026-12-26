//! K2 P4-04: the solver's saved macros in the operation draft. `macro.select` marks one, `macro.add` puts one (or a
//! word) into a phase, `macro.save` keeps an inline word or a phase of the draft, and the library lists them.
//!
//! The provenance adapter is the runtime's own (`c600_run::boundary::admit_preview` over the blocks the host and the
//! session keep), built as `c600_tools::workspace::Reader` builds it. That reader itself runs in
//! `c600-tools/tests/saved_macros.rs`. Source fixtures, the full kernel and the pinned I_a menu; no Windows evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::macros::{literal_digest, macro_record, stored_source, Alphabet, Macro, MACRO_PROVENANCE};
use c600_command::{
    code, solving, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, HeadlessFrames, MemoryStore,
    Origin, Overlay, Provenance, Receipt, RecordRead, RecordValue, Secret, Shell, Status, Table, TransactionKind,
    MACRO_SAVE_ROW, RECORD_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_run::boundary::{admit_preview, Pins, Store as Kept};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};

const SELECT: &str = "macro.select";
const ADD: &str = "macro.add";
const EDIT: &str = "operation.phase.edit";
const CORE: &str = "solving/draft/core";
const SECRET: [u8; 32] = [7; 32];

fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let assets = repo.join("assets");
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&assets).unwrap()), Arc::new(Context::load(&assets).unwrap()), menu)
    })
}

fn menu() -> Menu {
    let (_, context, menu) = model();
    Menu::from_record(context, menu).unwrap()
}

// ----- the host's adapter -----

fn contract() -> Pin {
    Pin::of("fixture-1", b"p4 fixture capability contract 1\n")
}

fn block_text(block: &Json) -> String {
    String::from_utf8(provenance::canonical(block)).unwrap()
}

/// The host's block of a word the solver composed of the words whose blocks are `parts`.
fn manual(parts: &[&str]) -> String {
    let mut block = provenance::manual(&contract());
    if let Json::Object(fields) = &mut block {
        let refs = parts.iter().map(|part| provenance::digest_ref("content", &sha256(part.as_bytes()))).collect();
        fields.insert("parts".into(), Json::List(refs));
    }
    block_text(&block)
}

/// A program's block. A built-in tool's word is admitted, the solver's own tool's is not (BND.84).
fn program(author: Author) -> String {
    let producer = Producer {
        contract: contract(),
        checker: None,
        author,
        module: sha256(b"a module"),
        entry: "run".into(),
        profile: Profile::Solving,
    };
    block_text(&provenance::program(&producer, false, &[]))
}

#[derive(Clone, Default)]
struct Reader(Arc<Mutex<Kept>>);

impl Provenance for Reader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "the block does not read"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = Kept::default();
        store.blocks.clone_from(&self.0.lock().unwrap().blocks);
        for part in kept.values() {
            store.keep(part.as_bytes());
        }
        admit_preview(block, &store, &Pins { contracts: vec![contract()], checkers: Vec::new() })
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.0.lock().unwrap();
        let digests = provenance::read(block).map(|read| provenance::field::parts(&read)).unwrap_or_default();
        digests.iter().filter_map(|d| String::from_utf8(kept.blocks.get(d)?.clone()).ok()).collect()
    }

    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        assert_eq!((target, source), ("draft", None));
        let mut kept = self.0.lock().unwrap();
        for part in parts {
            kept.keep(part.as_bytes());
        }
        Ok(manual(&parts.iter().map(String::as_str).collect::<Vec<_>>()))
    }
}

// ----- arguments -----

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn letters(moves: &[i64]) -> Value {
    Value::Array(moves.iter().copied().map(Value::Int).collect())
}

fn recipe(moves: &[i64]) -> Value {
    json::object([("recipe", Value::Array(vec![json::object([("kind", text("word")), ("moves", letters(moves))])]))])
}

fn typed(word: &str) -> Value {
    json::object([("text", text(word))])
}

fn stored(record: &str) -> Value {
    json::object([("record", text(record))])
}

/// A `MacroRevisionRef`.
fn revision(name: &str, version: i64) -> Value {
    json::object([("record", text(&macro_record(name))), ("version", Value::Int(version))])
}

fn select(reference: Value) -> Value {
    json::object([("macro", reference)])
}

fn add(phase: &str, operand: Value) -> Value {
    json::object([("macro", operand), ("phase", text(phase))])
}

fn edit(phase: &str, word: Value) -> Value {
    json::object([("phase", text(phase)), ("word", word)])
}

fn save(name: &str, word: Value) -> Value {
    json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)])
}

fn preview() -> Value {
    json::object([("draft", solving::draft_ref())])
}

// ----- the session -----

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

/// A session with the I_a menu and no provenance reader yet.
fn bare() -> Fixture {
    let kernel = model().0.clone();
    let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel, table, Secret::fixed(SECRET), store, "solve", start, protected);
    layer.pin_menu(model().1.clone(), menu()).unwrap();
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

fn fixture() -> Fixture {
    let mut f = bare();
    f.layer.set_provenance(Box::new(Reader::default()));
    f
}

fn open(store: MemoryStore) -> CommandLayer {
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    CommandLayer::open_with_menu(model().0.clone(), table, secret, store, model().1.clone(), menu()).unwrap()
}

/// A reopen by another start of the host: its reader keeps no block of the first one.
fn reopened(store: MemoryStore) -> Fixture {
    let mut layer = open(store);
    assert_eq!(layer.recovery(), None);
    layer.set_provenance(Box::new(Reader::default()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "again") }
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// A write: one durable record action, and neither the state, the preview nor a job.
    fn write(&mut self, row: &str, args: Value) {
        let mut expected = self.layer.revision().clone();
        expected.workspace += 1;
        let log = self.layer.store().log.len();
        let answer = self.call(row, args);
        assert!(
            matches!(answer.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{row}: {:?}",
            answer.status
        );
        assert_eq!(self.layer.revision(), &expected);
        assert_eq!(self.layer.store().log.len(), log + 1);
        assert_eq!(self.layer.store().log.last().unwrap().kind, TransactionKind::Record);
    }

    fn refused(&mut self, row: &str, args: Value, expected: &str) -> Error {
        let before = (self.layer.revision().clone(), self.layer.records().clone(), self.layer.store().log.len());
        let answer = self.call(row, args);
        assert_eq!(answer.status.code(), Some(expected), "{row}: {:?}", answer.status);
        assert_eq!(self.layer.revision(), &before.0);
        assert_eq!(self.layer.records(), &before.1);
        assert_eq!(self.layer.store().log.len(), before.2);
        let (Status::Refused(error) | Status::Failed(error)) = answer.status else { unreachable!() };
        error
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let answer = self.call(row, json::object([("hint", hint.to_json())]));
        assert_eq!(answer.status.code(), None, "{row}: {:?}", answer.status);
    }

    /// Previews the draft; its ID and letters.
    fn shown(&mut self) -> (u64, Vec<i64>) {
        let answer = self.call("operation.preview", preview());
        let Status::Running(id) = answer.status else { panic!("the preview: {:?}", answer.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        (id, self.layer.preview().unwrap().resolved.as_ref().unwrap().letters.clone())
    }

    fn keep(&mut self, name: &str, moves: &[i64], block: &str) {
        let args = [("payload", letters(moves)), ("provenance", text(block)), ("record", text(name))];
        self.write(RECORD_ROW, json::object(args));
    }

    fn block(&self, name: &str) -> &str {
        &self.layer.record(name).unwrap().provenance
    }

    fn parts(&self) -> &[Value] {
        self.layer.record(CORE).unwrap().payload.get("parts").unwrap().as_array().unwrap()
    }

    fn pin(&self, name: &str) -> RecordRead {
        RecordRead::of(name, self.layer.records().get(name))
    }
}

/// B4: a saved macro is selected, put into Core, previewed and executed. The selection and the saving move nothing,
/// and the draft holds the macro's version and digest, not its letters.
#[test]
fn b4_a_saved_macro_is_selected_added_previewed_and_executed() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("cycle", recipe(&[3, -7, 12])));
    assert!(f.layer.preview().is_none());
    assert!(f.layer.record(CORE).is_none(), "saving puts nothing into the draft");
    let before = (f.layer.revision().clone(), f.layer.store().log.len());
    let answer = f.call(SELECT, select(revision("cycle", 1)));
    assert_eq!((answer.job, answer.status), (None, Status::Accepted));
    assert_eq!((f.layer.revision().clone(), f.layer.store().log.len()), before, "a selection is no action");
    assert!(f.layer.record(CORE).is_none(), "selecting puts nothing into the draft");

    f.write(ADD, add("Core", revision("cycle", 1)));
    let pin = f.pin("macro/cycle");
    assert_eq!(f.parts(), [pin.to_json()]);
    assert!(f.layer.preview().is_none(), "adding previews nothing");
    let (id, word) = f.shown();
    assert_eq!(word, [3, -7, 12]);
    let resolved = f.layer.preview().unwrap().resolved.as_ref().unwrap();
    assert!(resolved.reads.contains(&pin), "the evidence names the macro's version");
    HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
    assert_eq!(f.layer.head_entry().unwrap().1, 3, "the macro's turns once");
}

/// The note of a macro's word names its record and its version, as the preview did, and says the same in the next
/// opening: for a draft that holds the macro alone, and for the first turns of it.
#[test]
fn the_note_of_a_macros_word_names_its_record_and_version() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[3, -7, 12])));
    f.write(ADD, add("Core", revision("m", 2)));
    let whole = || Origin::Macro { record: macro_record("m"), version: 2 };
    let mut frames = HeadlessFrames::new();
    let mut commit = |cut: Option<i64>, origin: Origin| {
        let asked = f.call("operation.preview", preview()).status;
        let Status::Running(mut id) = asked else { panic!("the preview: {asked:?}") };
        f.layer.run_jobs();
        if let Some(first) = cut {
            let part = json::object([("preview", Value::Int(id as i64)), ("first", Value::Int(first))]);
            let part = json::object([("draft", json::object([("part", part)]))]);
            let asked = f.call("operation.preview", part).status;
            let Status::Running(cut) = asked else { panic!("the part: {asked:?}") };
            f.layer.run_jobs();
            id = cut;
        }
        assert_eq!(f.layer.pending_preview().unwrap().origin.as_ref(), Some(&origin));
        frames.present(&mut f.shell, &mut f.layer, id).unwrap();
        let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
        origin.to_json()
    };
    let said = [commit(None, whole()), commit(Some(2), whole().part(2, 3))];
    for layer in [&f.layer, &open(f.layer.store().clone())] {
        let page = [("history", text("moves")), ("limit", Value::Int(2)), ("before", Value::Null), ("at", Value::Null)];
        let page = layer.history_page(&json::object(page)).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap();
        let origins: Vec<_> = entries.iter().rev().map(|entry| entry.get("origin").unwrap().clone()).collect();
        assert_eq!(origins, said);
    }
}

/// A reference names one version. Another one is refused, and the newest never takes its place.
#[test]
fn another_version_is_refused_and_never_replaced_by_the_newest() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1])));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[2, 3])));
    for (reference, expected) in [
        (revision("m", 1), code::REVISION_CHANGED),
        (revision("m", 3), code::REVISION_CHANGED),
        (revision("n", 1), code::NAMED_OBJECT_INVALID),
        (revision("m", 0), code::ARGUMENT_FORM),
        (json::object([("record", text("plain")), ("version", Value::Int(1))]), code::ARGUMENT_FORM),
        (json::object([("record", text("macro/m")), ("version", text("2"))]), code::ARGUMENT_FORM),
        (text("macro/m"), code::ARGUMENT_FORM),
    ] {
        for (row, args) in [(SELECT, select(reference.clone())), (ADD, add("Core", reference.clone()))] {
            assert_eq!(f.layer.availability_for(row, &args).unwrap_err().code, expected, "{row} {reference:?}");
            f.refused(row, args, expected);
        }
    }
    f.refused(ADD, add("Core", stored("macro/m")), code::ARGUMENT_FORM);
    f.refused(EDIT, edit("Core", stored("macro/m")), code::ARGUMENT_FORM);
    f.refused(ADD, add("phase-1", revision("m", 2)), code::ARGUMENT_FORM);
    f.write(ADD, add("Core", revision("m", 2)));
    assert_eq!(f.shown().1, [2, 3]);
}

/// A macro that changed after it was put in: its phase says so, gives no preview, and leaves the other phases to edit.
/// Its old content makes the phase whole again, whatever the version number is by then.
#[test]
fn a_changed_macro_stops_the_preview_and_says_so() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(ADD, add("Core", revision("m", 1)));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[3])));
    let error = f.refused("operation.preview", preview(), code::REVISION_CHANGED);
    assert!(error.detail.contains("`m`") && error.detail.contains("changed"), "{}", error.detail);
    f.write(EDIT, edit("Cleanup", typed("word[5]")));
    let [prepare, core, cleanup] = f.layer.draft_phases();
    assert_eq!((prepare.word, cleanup.word), (Ok(vec![]), Ok(vec![5])));
    assert_eq!((core.phase, core.record, core.word), ("Core", CORE, Err(error)));
    assert_eq!(core.parts, f.parts(), "the phase still names the macro");
    f.step(Direction::Undo);
    f.step(Direction::Undo);
    assert_eq!(f.layer.records()["macro/m"].version, 3);
    assert_eq!(f.shown().1, [1, 2]);
    assert_eq!(f.layer.draft_phases()[1].word, Ok(vec![1, 2]));
}

/// The window's list: each macro in name order with its version, its length and its digest, whichever puzzle it is of.
/// The selection follows the content the solver chose: another content, or none, is no selection any more.
#[test]
fn the_library_lists_each_macro_with_its_version_and_the_selection() {
    let mut f = fixture();
    assert!(f.layer.macro_library().is_empty() && f.layer.selected_macro().is_none());
    f.write(MACRO_SAVE_ROW, save("b", recipe(&[1, 2])));
    f.write(MACRO_SAVE_ROW, save("b", recipe(&[4, 5, 6])));
    let word = Value::Array(vec![letters(&[17, 12])]);
    f.write(MACRO_SAVE_ROW, save("a", json::object([("menu", word)])));
    let listed = f.layer.macro_library();
    let said = |m: &c600_command::LibraryMacro| m.word.clone().unwrap();
    let row =
        |m: &c600_command::LibraryMacro| (m.name.clone(), m.reference.to_json(), said(m).alphabet, said(m).length);
    assert_eq!(
        listed.iter().map(row).collect::<Vec<_>>(),
        [("a".to_owned(), revision("a", 1), Alphabet::Menu, 1), ("b".to_owned(), revision("b", 2), Alphabet::Full, 3)]
    );
    assert_eq!(said(&listed[1]).literal, literal_digest(Alphabet::Full, &[4, 5, 6]));

    f.call(SELECT, select(listed[1].reference.to_json()));
    assert_eq!(f.layer.selected_macro(), Some(Ok(listed[1].clone())));
    f.step(Direction::Undo);
    assert_eq!(f.layer.selected_macro(), Some(Ok(listed[1].clone())), "another macro's step changes nothing");
    f.step(Direction::Undo);
    let problem = |f: &Fixture| f.layer.selected_macro().unwrap().unwrap_err();
    assert_eq!(problem(&f).code, code::REVISION_CHANGED);
    assert!(problem(&f).detail.contains("changed"), "{:?}", problem(&f));
    f.step(Direction::Undo);
    assert!(problem(&f).detail.contains("gone"), "{:?}", problem(&f));
    f.step(Direction::Redo);
    f.step(Direction::Redo);
    assert_eq!(f.layer.selected_macro().unwrap().unwrap().reference.version, 6, "the same content again");
    assert!(reopened(f.layer.store().clone()).layer.selected_macro().is_none());
}

/// No macro disappears from the library, and none looks usable that `macro.add` refuses: one whose turns are not the ones
/// its digest names, one of an older version's contracts, one that is no macro at all, one of the twist menu and one whose
/// block the reader does not know. The reason is the one that `macro.add` gives.
#[cfg(debug_assertions)]
#[test]
fn a_macro_that_cannot_be_used_is_listed_with_the_reason() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("good", recipe(&[1, 2])));
    f.write(MACRO_SAVE_ROW, save("menu", json::object([("menu", Value::Array(vec![letters(&[17, 12])]))])));
    let good = f.layer.record("macro/good").unwrap().clone();
    let with = |field: &str, value: Value| {
        let Value::Object(mut fields) = good.payload.clone() else { unreachable!() };
        fields.insert(field.to_owned(), value);
        RecordValue { payload: Value::Object(fields), provenance: good.provenance.clone() }
    };
    let old = ["relation", "trace", "word"].map(|key| (key, text("word-key/0")));
    let unknown = RecordValue { provenance: "from elsewhere".to_owned(), ..good.clone() };
    for (name, value) in [
        ("damaged", with("letters", letters(&[1, 3]))),
        ("empty", with("letters", Value::Null)),
        ("foreign", unknown),
        ("old", with("keys", json::object(old))),
    ] {
        f.layer.fault_replace_record(&format!("macro/{name}"), value);
    }
    let listed = f.layer.macro_library();
    let names: Vec<_> = listed.iter().map(|m| (&*m.name, m.word.is_some(), m.refusal.is_none())).collect();
    let expected = [
        ("damaged", false, false),
        ("empty", false, false),
        ("foreign", true, false),
        ("good", true, true),
        ("menu", true, false),
        ("old", false, false),
    ];
    assert_eq!(names, expected);
    for m in listed.iter().filter(|m| m.refusal.is_some()) {
        let refusal = m.refusal.clone().unwrap();
        assert!(!refusal.detail.is_empty(), "{m:?}");
        assert_eq!(f.refused(ADD, add("Core", m.reference.to_json()), refusal.code), refusal, "{}", m.name);
    }
    let reason = |name: &str| listed.iter().find(|m| m.name == name).unwrap().refusal.clone().unwrap().detail;
    assert!(reason("damaged").contains("damaged") && reason("old").contains("another version"));
    assert_ne!(reason("empty"), reason("damaged"));

    // Pages of the library hold the same macros, each once.
    let (mut paged, mut after) = (Vec::new(), None::<String>);
    loop {
        let page: Vec<_> = f.layer.macro_library_after(after.as_deref()).take(4).collect();
        let Some(last) = page.last() else { break };
        after = Some(last.reference.record.clone());
        paged.extend(page);
    }
    assert_eq!(paged, listed);
}

/// A phase whose record does not read says so, and is no empty phase.
#[cfg(debug_assertions)]
#[test]
fn a_damaged_phase_is_no_empty_one() {
    let mut f = fixture();
    let phase = |f: &Fixture, at: usize| f.layer.draft_phases()[at].word.clone();
    assert_eq!(phase(&f, 1), Ok(Vec::new()));
    let damaged = RecordValue { payload: json::object([("parts", text("lost"))]), provenance: "lost".to_owned() };
    f.layer.fault_replace_record(CORE, damaged);
    assert_eq!(phase(&f, 1).unwrap_err().code, code::NAMED_OBJECT_INVALID);
    assert_eq!(phase(&f, 0), Ok(Vec::new()));
}

/// A preview that reads a saved phase still names a program's word in it, as a preview of the phase does (OV-5).
#[test]
fn a_saved_phase_keeps_the_label_of_a_programs_word() {
    let mut f = fixture();
    f.keep("tool", &[7, 8], &program(Author::BuiltIn));
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(ADD, add("Core", stored("tool")));
    f.write(MACRO_SAVE_ROW, save("whole", stored(CORE)));
    f.write(EDIT, edit("Core", typed("word[]")));
    f.write(ADD, add("Core", revision("whole", 1)));
    f.shown();
    let source = f.layer.preview().unwrap().source.as_ref().expect("the label of the word");
    let classes = source.get("classes").and_then(Value::as_array).unwrap();
    assert_eq!(classes, [text("built_in"), text("own")]);
}

/// The other operands append their turns: a typed word, a recipe and a kept record. Nothing is added for an empty word.
#[test]
fn a_word_is_appended_after_what_the_phase_holds() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[9])));
    f.keep("kept", &[4], &manual(&[]));
    f.write(ADD, add("Core", typed("word[1, -2]")));
    f.write(ADD, add("Core", revision("m", 1)));
    f.write(ADD, add("Core", recipe(&[3])));
    f.write(ADD, add("Core", stored("kept")));
    assert_eq!(f.shown().1, [1, -2, 9, 3, 4]);
    for empty in [typed("word[]"), json::object([("recipe", Value::Array(Vec::new()))])] {
        f.refused(ADD, add("Core", empty), c600_kernel::codes::RECIPE_SHAPE);
    }
    f.refused(ADD, add("Core", typed("word[1,")), code::ARGUMENT_FORM);
    f.refused(ADD, add("Core", stored("missing")), code::NAMED_OBJECT_INVALID);
    f.refused(ADD, add("Core", stored(CORE)), code::NAMED_OBJECT_INVALID);
    f.refused(ADD, add("Core", Value::Null), code::ARGUMENT_FORM);
}

/// The draft holds turns of the retained puzzle. A macro of the twist menu is listed and selected, and it does not go
/// in; nor does a shipped correction, since each of the 36 has letters that only Jumble has.
#[test]
fn menu_words_and_corrections_need_jumble_on() {
    use c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON;
    let mut f = fixture();
    let word = Value::Array(vec![letters(&[17, 12])]);
    f.write(MACRO_SAVE_ROW, save("j", json::object([("menu", word)])));
    assert_eq!(f.call(SELECT, select(revision("j", 1))).status, Status::Accepted);
    f.refused(ADD, add("Core", revision("j", 1)), MENU_WORD_NEEDS_JUMBLE_ON);
    let correction = |id: i64| json::object([("correction", Value::Int(id))]);
    for id in [0, 1, 35] {
        f.refused(ADD, add("Core", correction(id)), MENU_WORD_NEEDS_JUMBLE_ON);
    }
    let context = &model().1;
    let items = menu().for_cap(context, 0).unwrap();
    let retained = |item: u8| items[item as usize].kidx.is_some_and(|k| context.kplus.a4_word(0, k).is_some());
    for id in 0..36 {
        let word = c600_jumble::corrections::catalogue().unwrap().lookup(id).unwrap().letters();
        assert!(word.iter().any(|&(_, item)| !retained(item)), "correction {id}");
    }
    f.refused(ADD, add("Core", correction(36)), code::NAMED_OBJECT_INVALID);
    f.refused(ADD, add("Core", correction(-1)), code::ARGUMENT_FORM);
    f.refused(ADD, add("Core", json::object([("correction", text("0"))])), code::ARGUMENT_FORM);
}

/// `macro.add` is one undoable step, and a reopen by another start of the host previews the same word.
#[test]
fn an_added_macro_survives_undo_redo_and_a_reopen() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(EDIT, edit("Core", typed("word[4]")));
    let before = f.layer.record(CORE).cloned();
    f.write(ADD, add("Core", revision("m", 1)));
    let after = f.layer.record(CORE).cloned();
    f.step(Direction::Undo);
    assert_eq!(f.layer.record(CORE).cloned(), before);
    f.step(Direction::Undo);
    f.step(Direction::Undo);
    assert!(f.layer.record("macro/m").is_none());
    for _ in 0..3 {
        f.step(Direction::Redo);
    }
    assert_eq!(f.layer.record(CORE).cloned(), after);
    let mut again = reopened(f.layer.store().clone());
    assert_eq!(again.layer.records(), f.layer.records());
    assert_eq!(again.shown().1, [4, 1, 2]);
}

/// A reopen admits only what `macro.add` writes: from the shell, onto the phase as it was, with a pin that the journal's
/// own records answer.
#[test]
fn a_forged_add_does_not_reopen() {
    let mut f = fixture();
    let menu = Value::Array(vec![letters(&[17, 12])]);
    f.write(MACRO_SAVE_ROW, save("j", json::object([("menu", menu)])));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(ADD, add("Core", revision("m", 1)));
    let store = f.layer.store().clone();
    assert_eq!(open(store.clone()).recovery(), None);
    let menu_pin = f.pin("macro/j").to_json();
    let forged = |row: &str, parts: Vec<Value>| {
        let payload = json::object([("parts", Value::Array(parts))]);
        let provenance = format!("{row}/{CORE}/{}", c600_command::digest(&payload));
        RecordValue { payload, provenance }
    };
    let (first, pin) = (f.parts()[0].clone(), f.parts()[1].clone());
    let Value::Object(mut newer) = pin.clone() else { unreachable!() };
    newer.insert("version".into(), Value::Int(2));
    let Value::Object(mut other) = pin.clone() else { unreachable!() };
    other.insert("digest".into(), text(&"0".repeat(64)));
    let cases = [
        ("another earlier part", ADD, vec![json::object([("letters", letters(&[5]))]), pin.clone()]),
        ("a lost earlier part", ADD, vec![pin.clone()]),
        ("nothing added", ADD, vec![first.clone()]),
        ("two macros at once", ADD, vec![first.clone(), pin.clone(), pin.clone()]),
        ("a version that is not there yet", ADD, vec![first.clone(), Value::Object(newer)]),
        ("another digest", ADD, vec![first.clone(), Value::Object(other)]),
        ("a macro of the menu", ADD, vec![first.clone(), menu_pin]),
        ("a macro under the edit row", EDIT, vec![pin.clone()]),
        ("a macro under the twist row", "operation.phase.append_twist", vec![first, pin]),
    ];
    for (what, row, parts) in cases {
        let mut bad = store.clone();
        let tx = bad.log.last_mut().unwrap();
        tx.row = row.into();
        tx.record.as_mut().unwrap().value = Some(forged(row, parts));
        assert_eq!(open(bad).recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION), "{what}");
    }
    let mut bad = store;
    bad.log.last_mut().unwrap().caller = Caller::Runtime { run: "r".into() };
    assert_eq!(open(bad).recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
}

/// An inline macro carries the host's own block of a word the solver wrote, so its reader admits it. The writer put
/// the plain text `macro.save` there, which `assemble` takes as a part without reading it and admission refuses.
#[test]
fn an_inline_macro_carries_the_hosts_block_and_reopens() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    assert_eq!(f.block("macro/m"), manual(&[]));
    f.write(ADD, add("Core", revision("m", 1)));
    let store = f.layer.store().clone();
    let mut again = reopened(store.clone());
    assert_eq!(again.block("macro/m"), manual(&[]));
    assert_eq!(again.shown().1, [1, 2]);

    let part = manual(&[]);
    let (listed, tool) = (manual(&[&part]), program(Author::BuiltIn));
    let bare = part.trim_end().to_owned();
    for block in ["x", "", "null", &listed, &tool, &bare] {
        let mut bad = store.clone();
        bad.log[0].record.as_mut().unwrap().value.as_mut().unwrap().provenance = block.to_owned();
        assert_eq!(open(bad).recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION), "{block}");
    }
}

/// A macro saved before, with the old text, stays readable: it is listed, it reopens, and the host's reader is asked
/// about the solver's own word in place of the text. The draft still asks the reader; without one it gives nothing.
#[test]
fn a_macro_with_the_old_text_stays_usable() {
    let mut f = bare();
    f.write(MACRO_SAVE_ROW, save("old", recipe(&[6, -2])));
    assert_eq!(f.block("macro/old"), MACRO_PROVENANCE, "no reader, so the row's own text");
    f.refused(ADD, add("Core", revision("old", 1)), code::NOT_GRANTED);
    let mut again = reopened(f.layer.store().clone());
    assert_eq!(again.layer.macro_base()[0].letters, [6, -2]);
    again.write(ADD, add("Core", revision("old", 1)));
    assert_eq!(again.shown().1, [6, -2]);
    assert_eq!(again.block("macro/old"), MACRO_PROVENANCE, "the record stays as it was written");
}

/// A phase of the draft is saved as a macro of its turns. Its block lists the blocks of the words in it (BND.24), and
/// its source pins the phase. The macro stays as saved when the phase changes, and a reopen by another start of the host
/// admits it with the blocks the session kept.
#[test]
fn a_phase_of_the_draft_is_saved_as_a_macro() {
    let mut f = fixture();
    let (tool, inline) = (program(Author::BuiltIn), manual(&[]));
    f.keep("tool", &[7, 8], &tool);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(ADD, add("Core", stored("tool")));
    f.write(ADD, add("Core", revision("m", 1)));
    f.write(ADD, add("Core", stored("tool")));
    let phase = f.pin(CORE);
    f.write(MACRO_SAVE_ROW, save("whole", stored(CORE)));
    let saved = Macro::from_payload(&f.layer.record("macro/whole").unwrap().payload).unwrap();
    assert_eq!((saved.alphabet, &*saved.letters), (Alphabet::Full, &[4, 7, 8, 1, 2, 7, 8][..]));
    assert_eq!(saved.source, stored_source(CORE, &phase.digest));
    assert_eq!(f.block("macro/whole"), manual(&[&tool, &inline]), "each contributing block once, in order");

    f.write(EDIT, edit("Core", typed("word[]")));
    f.write(ADD, add("Core", revision("whole", 1)));
    assert_eq!(f.shown().1, [4, 7, 8, 1, 2, 7, 8]);
    let mut again = reopened(f.layer.store().clone());
    assert_eq!(again.shown().1, [4, 7, 8, 1, 2, 7, 8]);
}

/// A phase that is one kept word keeps that word's block, so what made the word still shows. A phase of typed turns
/// alone is the solver's own word.
#[test]
fn a_saved_phase_keeps_the_origin_of_its_word() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, 8], &tool);
    f.write(EDIT, edit("Core", stored("tool")));
    f.write(EDIT, edit("Prepare", typed("word[5]")));
    f.write(MACRO_SAVE_ROW, save("tooled", stored(CORE)));
    f.write(MACRO_SAVE_ROW, save("own", stored("solving/draft/prepare")));
    assert_eq!((f.block("macro/tooled"), f.block("macro/own")), (&*tool, &*manual(&[])));
    f.write(EDIT, edit("Core", typed("word[]")));
    f.write(EDIT, edit("Prepare", typed("word[]")));
    f.write(ADD, add("Core", revision("tooled", 1)));
    assert_eq!(f.shown().1, [7, 8]);
    let source = f.layer.preview().unwrap().source.as_ref().expect("the program's label");
    assert_eq!(source.get("producer"), Some(&text("program")));
}

/// Saving a phase refuses what a preview of it would refuse, and what is no word.
#[test]
fn a_phase_that_gives_no_word_is_not_saved() {
    let mut f = fixture();
    f.refused(MACRO_SAVE_ROW, save("a", stored(CORE)), code::NAMED_OBJECT_INVALID);
    f.write(EDIT, edit("Core", typed("word[]")));
    f.refused(MACRO_SAVE_ROW, save("a", stored(CORE)), code::NAMED_OBJECT_INVALID);
    f.refused(MACRO_SAVE_ROW, save("a", stored("solving/draft")), code::NAMED_OBJECT_INVALID);
    f.refused(MACRO_SAVE_ROW, save("a", stored("solving/target")), code::NAMED_OBJECT_INVALID);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1])));
    f.write(ADD, add("Core", revision("m", 1)));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[2])));
    f.refused(MACRO_SAVE_ROW, save("a", stored(CORE)), code::REVISION_CHANGED);
    let args = json::object([("name", text("a")), ("word", stored(CORE))]);
    f.refused(MACRO_SAVE_ROW, args, code::CONFIRMATION_REQUIRED);
}

/// `reserved_write`'s rule for a saved phase: the macro's letters, its block and its pin are the phase's as the journal
/// holds it at that point. A macro without a pin is one of letters alone. Its block may be the one of a word that was handed
/// out, which the journal does not hold, so any block of the form counts, and it never says less than the solver's own.
#[test]
fn a_forged_macro_of_a_phase_does_not_reopen() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, 8], &tool);
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(ADD, add("Core", stored("tool")));
    f.write(MACRO_SAVE_ROW, save("whole", stored(CORE)));
    let store = f.layer.store().clone();
    assert_eq!(open(store.clone()).recovery(), None);
    type Forge = Box<dyn Fn(&mut RecordValue)>;
    let macro_of = |change: fn(&mut Macro)| -> Forge {
        Box::new(move |value| {
            let mut read = Macro::from_payload(&value.payload).unwrap();
            change(&mut read);
            read.length = read.letters.len() as u64;
            read.literal = literal_digest(Alphabet::Full, &read.letters);
            value.payload = read.to_payload();
        })
    };
    let block = |block: String| -> Forge { Box::new(move |value| value.provenance.clone_from(&block)) };
    let cases = [
        ("other letters", macro_of(|m| m.letters = vec![4])),
        ("another phase", macro_of(|m| m.source = stored_source("solving/draft/prepare", &"0".repeat(64)))),
        ("another digest", macro_of(|m| m.source = stored_source(CORE, &"0".repeat(64)))),
        ("the word's block hidden", block(manual(&[]))),
        ("the old text", block(MACRO_PROVENANCE.into())),
        ("the tool's block alone", block(tool)),
    ];
    let reopened = |forges: &[&Forge]| {
        let mut forged = store.clone();
        for forge in forges {
            forge(forged.log.last_mut().unwrap().record.as_mut().unwrap().value.as_mut().unwrap());
        }
        open(forged).recovery().map(|e| e.code)
    };
    for (what, forge) in &cases {
        assert_eq!(reopened(&[forge]), Some(code::UNADMITTED_JOURNAL_ACTION), "{what}");
    }
    let inline = macro_of(|m| m.source = Value::Null);
    assert_eq!(reopened(&[&inline]), None, "letters alone, with the makers named");
    for text in ["", "{}", "own"] {
        let refused = reopened(&[&inline, &block(text.to_owned())]);
        assert_eq!(refused, Some(code::UNADMITTED_JOURNAL_ACTION), "letters alone, and `{text}` for a block");
    }
}

/// The macros are the solver's: no run selects or adds one, no entry serves either row, and with Jumble on the draft
/// takes none while the library still selects.
#[test]
fn no_program_reaches_the_macros() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1])));
    for (row, args) in [(SELECT, select(revision("m", 1))), (ADD, add("Core", revision("m", 1)))] {
        let call = f.shell.prepare(&f.layer, row, args).unwrap();
        let answer = f.layer.invoke(&Caller::Runtime { run: "run".into() }, call);
        assert_eq!(answer.status.code(), Some(code::NOT_GRANTED), "{row}");
        let overlay = Overlay { module: "tools/test".into(), entry: "run".into() };
        assert_eq!(f.layer.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
    let revision_now = f.layer.revision().to_json();
    let on = f.call(c600_command::JUMBLE_ON_ROW, json::object([("revision", revision_now)]));
    assert!(matches!(on.status, Status::Committed(_)), "{:?}", on.status);
    assert_eq!(f.layer.availability(ADD).unwrap_err().code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    f.refused(ADD, add("Core", revision("m", 1)), code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    assert_eq!(f.call(SELECT, select(revision("m", 1))).status, Status::Accepted);
}

/// The solver's pick of a target belongs to the state it was picked at. A playback stops at it, and the step action
/// does not bind the old pick to a head that has moved since; the solver picks again and plays on from the next step.
#[test]
fn a_played_target_stops_for_the_solver_and_never_binds_an_old_pick() {
    use c600_command::{MemoryRecorder, PlayStatus, RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW};
    let mut f = fixture();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    let kernel = &model().0;
    let rows = kernel.positions(&kernel.solved(), &(0..1200).collect::<Vec<_>>()).unwrap();
    let first = rows.iter().find(|r| r.orbit >= 0).unwrap();
    let same = rows.iter().find(|r| r.orbit == first.orbit && r.piece != first.piece).unwrap();
    let (first, same) = (first.piece as i64, same.piece as i64);
    let pick = |piece: i64, home: i64| json::object([("piece", Value::Int(piece)), ("destination", Value::Int(home))]);

    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1])));
    f.call(RECORDING_START_ROW, json::object([("name", text("r"))]));
    assert_eq!(f.call(SELECT, select(revision("m", 1))).status, Status::Accepted);
    f.write(solving::TARGET_ROW, pick(first, same));
    f.write(EDIT, edit("Core", typed("word[3]")));
    f.call(RECORDING_STOP_ROW, json::object([("recording", text("r"))]));
    let steps: Vec<_> = f.layer.recording("r").unwrap().steps.iter().map(|step| step.row.clone()).collect();
    assert_eq!(steps, [solving::TARGET_ROW, EDIT], "a selection is no step of the work");
    f.write(solving::TARGET_ROW, pick(same, first));
    let play = |f: &mut Fixture, args: Value| {
        let answer = f.call(RECORDING_PLAY_ROW, args);
        assert!(matches!(answer.status, Status::Running(_)), "{:?}", answer.status);
        f.layer.run_jobs();
        f.layer.playback("r").unwrap().status.clone()
    };
    let recorded = json::object([("recording", text("r"))]);
    let target = |f: &Fixture| f.layer.current_target().map(|t| (t.piece, t.destination, t.current));

    // At the head it was picked at, the solver's own press binds it.
    assert_eq!(play(&mut f, recorded.clone()), PlayStatus::Waiting(0));
    assert_eq!(target(&f), Some((same, first, true)), "the playback binds nothing");
    let bound = f.shell.step(&mut f.layer, "r", false).unwrap();
    assert!(matches!(bound.status, Status::Completed(_)), "{:?}", bound.status);
    assert_eq!(target(&f), Some((first, same, true)));

    // A turn later the recorded pick is not the solver's any more.
    let (id, _) = f.shown();
    HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    let turned = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert!(matches!(turned.status, Status::Committed(_)), "{:?}", turned.status);
    let from = |n: i64| json::object([("from", Value::Int(n)), ("recording", text("r"))]);
    assert_eq!(play(&mut f, from(0)), PlayStatus::Waiting(0));
    assert_eq!(target(&f), Some((first, same, false)));
    let log = f.layer.store().log.len();
    assert_eq!(f.shell.step(&mut f.layer, "r", false).unwrap_err().code, code::REVISION_CHANGED);
    assert_eq!((target(&f), f.layer.store().log.len()), (Some((first, same, false)), log));
    let now = f.layer.revision().clone();
    f.shell.set_picked_target(&mut f.layer, Some((first, &now)), Some((same, &now))).unwrap();
    assert_eq!(play(&mut f, from(1)), PlayStatus::Finished);
    assert_eq!(target(&f), Some((first, same, true)));
}

/// A recorded commit of the draft keeps the origin of its word, as a saved phase does: none for typed turns, the block
/// of the one kept word, or the host's block over several. So the solver can play it again and convert it.
#[test]
fn a_recorded_commit_of_the_draft_keeps_the_origin_of_its_word() {
    use c600_command::{MemoryRecorder, RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW};
    let mut f = fixture();
    f.layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7], &tool);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    let (inline, mut frames) = (manual(&[]), HeadlessFrames::new());
    let words = [
        (typed("word[3]"), None),
        (stored("tool"), Some(tool.clone())),
        (revision("m", 1), Some(manual(&[&tool, &inline]))),
    ];
    for (n, (word, block)) in words.into_iter().enumerate() {
        let name = format!("r{n}");
        f.write(ADD, add("Core", word));
        let (id, _) = f.shown();
        let literal = f.layer.preview().unwrap().literal.clone();
        frames.present(&mut f.shell, &mut f.layer, id).unwrap();
        f.call(RECORDING_START_ROW, json::object([("name", text(&name))]));
        let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{name}: {:?}", done.status);
        f.call(RECORDING_STOP_ROW, json::object([("recording", text(&name))]));
        let step = f.layer.recording(&name).unwrap().steps[0].clone();
        assert_eq!(step.block(), block.as_deref(), "{name}");
        f.call(RECORDING_PLAY_ROW, json::object([("recording", text(&name))]));
        f.layer.run_jobs();
        let again = f.shell.step_preview(&mut f.layer, &name).unwrap();
        assert!(matches!(again.status, Status::Running(_)), "{name}: {:?}", again.status);
        f.layer.run_jobs();
        assert_eq!(f.layer.preview().unwrap().literal, literal, "{name}");
    }
}

/// The blocks a saved phase lists are kept by their digest with the action that wrote it (CT-BND-27).
#[test]
fn the_save_keeps_the_blocks_it_lists() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7], &tool);
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(ADD, add("Core", stored("tool")));
    f.write(MACRO_SAVE_ROW, save("whole", stored(CORE)));
    let kept = &f.layer.store().log.last().unwrap().blocks;
    assert_eq!(kept.iter().map(|b| sha256_hex(b.as_bytes())).collect::<Vec<_>>(), [sha256_hex(tool.as_bytes())]);
}
