//! K2 P4-04: the solver's saved macros in the operation draft. `macro.select` marks one, `macro.add` puts one (or a
//! word) into a phase, `macro.save` keeps an inline word or a phase of the draft, and the library lists them.
//!
//! The provenance adapter is the runtime's own (`c600_run::boundary::admit_preview` over the blocks the host and the
//! session keep), built as `c600_tools::workspace::Reader` builds it. That reader itself runs in
//! `c600-tools/tests/saved_macros.rs`. Source fixtures, the full kernel and the pinned I_a menu; no Windows evidence.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::assistance::Import;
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

mod older;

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
    program_that(author, false)
}

fn program_that(author: Author, read_the_state: bool) -> String {
    let producer = Producer {
        contract: contract(),
        checker: None,
        author,
        module: sha256(b"a module"),
        entry: "run".into(),
        profile: Profile::Solving,
    };
    block_text(&provenance::program(&producer, read_the_state, &[]))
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

    /// A step of the history that macros, their notes and the draft stand in.
    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).unwrap();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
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
        if cut.is_some() {
            // The first commit emptied the draft, and the solver takes the macro back into it.
            f.write(EDIT, edit("Core", stored("solving/draft")));
        }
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
    // What takes the macro back between them is a step of the desk.
    let said = [commit(None, whole()), commit(Some(2), whole().part(2, 3))];
    for layer in [&f.layer, &open(f.layer.store().clone())] {
        let page = [("history", text("moves")), ("limit", Value::Int(3)), ("before", Value::Null), ("at", Value::Null)];
        let page = layer.history_page(&json::object(page)).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap();
        let origins: Vec<_> = entries.iter().rev().map(|e| e.get("origin").unwrap().clone()).collect();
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
    assert_eq!(f.refused("operation.preview", preview(), code::NAMED_OBJECT_INVALID).detail, "invalid phase");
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

/// Never: a macro of the row has turns that were made with a beginning of it already, wherever the row stood; or the solve
/// with that macro does not open again.
#[test]
fn what_a_beginning_left_is_saved_without_the_turns_that_were_made() {
    for (phase, record) in [("Core", CORE), ("Prepare", "solving/draft/prepare")] {
        let mut f = fixture();
        f.write(MACRO_SAVE_ROW, save("m", recipe(&[20, 21, 22])));
        f.write(EDIT, edit(phase, typed("word[1, 2, 3, 4, 5, 6, 7, 8, 9]")));
        f.write(ADD, add(phase, revision("m", 1)));
        f.begin(5);
        f.write(MACRO_SAVE_ROW, save("rest", stored(CORE)));
        assert_eq!(f.saved("rest").letters, [6, 7, 8, 9, 20, 21, 22], "{phase}");
        assert_eq!(f.block("macro/rest"), manual(&[&manual(&[])]), "{phase}: the macro in it is named");
        f.begin(6);
        f.write(MACRO_SAVE_ROW, save("last", stored(CORE)));
        assert_eq!(f.saved("last").letters, [22], "{phase}: the end of a macro that was made in part");
        f.play(preview());
        for name in [CORE, record] {
            f.refused(MACRO_SAVE_ROW, save("none", stored(name)), code::NAMED_OBJECT_INVALID);
        }
        f.turn_back();
        f.write(MACRO_SAVE_ROW, save("again", stored(CORE)));
        assert_eq!(f.saved("again").letters, [22], "{phase}");
        let again = reopened(f.layer.store().clone());
        assert_eq!(again.layer.records(), f.layer.records(), "{phase}");
    }
}

/// Never: a journal gives a macro of the rest of a row the turns that were made already; or a solve in which an older build
/// saved the whole record as a macro does not open any more.
#[test]
fn a_macro_of_the_rest_of_a_row_is_read_by_what_it_pins() {
    let mut f = fixture();
    f.write(EDIT, edit("Core", typed("word[1, 2, 3, 4]")));
    let whole = f.pin(CORE).digest;
    f.begin(1);
    f.write(MACRO_SAVE_ROW, save("rest", stored(CORE)));
    let (store, rest) = (f.layer.store().clone(), f.saved("rest"));
    assert_ne!(rest.stored(), Some((CORE, &*whole)), "the record holds the turn that was made, too");
    let pinned = |digest: &str, letters: &[i64]| {
        let mut old = store.clone();
        let mut read = Macro { source: stored_source(CORE, digest), letters: letters.to_vec(), ..rest.clone() };
        (read.length, read.literal) = (letters.len() as u64, literal_digest(Alphabet::Full, letters));
        let value = old.log.last_mut().unwrap().record.as_mut().unwrap().value.as_mut().unwrap();
        value.payload = read.to_payload();
        open(old).recovery().map(|error| error.code)
    };
    let (_, own) = rest.stored().unwrap();
    assert_eq!((pinned(own, &[2, 3, 4]), pinned(&whole, &[1, 2, 3, 4])), (None, None));
    for (digest, letters) in [(own, &[1, 2, 3, 4][..]), (&*whole, &[2, 3, 4]), (own, &[3, 4])] {
        assert_eq!(pinned(digest, letters), Some(code::UNADMITTED_JOURNAL_ACTION), "{letters:?}");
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

/// The solver's pick of a target belongs to the state it was picked at. A playback of a recording that an earlier build
/// made stops at it, and the step action
/// does not bind the old pick to a head that has moved since; the solver picks again and plays on from the next step.
#[test]
fn a_played_target_stops_for_the_solver_and_never_binds_an_old_pick() {
    use c600_command::{MemoryRecorder, PlayStatus, Recorded, RECORDING_PLAY_ROW};
    let mut f = fixture();
    let kernel = &model().0;
    let rows = kernel.positions(&kernel.solved(), &(0..1200).collect::<Vec<_>>()).unwrap();
    let first = rows.iter().find(|r| r.orbit >= 0).unwrap();
    let same = rows.iter().find(|r| r.orbit == first.orbit && r.piece != first.piece).unwrap();
    let (first, same) = (first.piece as i64, same.piece as i64);
    let pick = |piece: i64, home: i64| json::object([("piece", Value::Int(piece)), ("destination", Value::Int(home))]);

    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1])));
    let mut tape = older::Tape::start(&f.layer, "r");
    for (row, args) in [(solving::TARGET_ROW, pick(first, same)), (EDIT, edit("Core", typed("word[3]")))] {
        let answer = tape.press(&mut f.layer, &mut f.shell, row, args);
        assert!(matches!(answer.status, Status::Completed(_)), "{row}: {:?}", answer.status);
    }
    let (made, recorder) = (tape.stop(&f.layer, |_| None), MemoryRecorder::new());
    recorder.put(Recorded { recordings: [("r".to_owned(), made)].into(), ..Recorded::default() });
    f.layer.set_recorder(Box::new(recorder)).unwrap();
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
    // Each commit empties the draft, so each word stands in it by itself.
    let words = [
        (vec![typed("word[3]")], None),
        (vec![stored("tool")], Some(tool.clone())),
        (vec![stored("tool"), revision("m", 1)], Some(manual(&[&tool, &inline]))),
    ];
    for (n, (word, block)) in words.into_iter().enumerate() {
        let name = format!("r{n}");
        word.into_iter().for_each(|word| f.write(ADD, add("Core", word)));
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

// ----- a macro looked at, put in a phase's place, noted and saved from the history -----

const REPLACE: &str = "macro.replace";
const NOTE: &str = "macro.metadata.set";

/// The draft of one saved macro.
fn alone(name: &str, version: i64) -> Value {
    json::object([("draft", select(revision(name, version)))])
}

fn replace(phase: &str, reference: Value) -> Value {
    add(phase, reference)
}

fn note(reference: Value, tile: Option<(i64, i64)>, note: &str) -> Value {
    let tile = tile
        .map_or(Value::Null, |(lit, colour)| json::object([("colour", Value::Int(colour)), ("lit", Value::Int(lit))]));
    json::object([("macro", reference), ("metadata", json::object([("note", text(note)), ("tile", tile)]))])
}

/// The word of the entries `first` to `last` of the history.
fn entries(first: u64, last: u64) -> Value {
    let bounds = [("first", Value::Int(first as i64)), ("last", Value::Int(last as i64))];
    json::object([("history", json::object(bounds))])
}

impl Fixture {
    /// Previews what `args` draft; its number.
    fn look(&mut self, args: Value) -> u64 {
        let answer = self.call("operation.preview", args);
        let Status::Running(id) = answer.status else { panic!("the preview: {:?}", answer.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        id
    }

    fn letters_shown(&self) -> Vec<i64> {
        let recipe = &self.layer.preview().expect("a preview").recipe;
        model().0.letters(recipe).unwrap().into_iter().map(i64::from).collect()
    }

    /// Whose word the pending preview shows (OV-5).
    fn label(&self) -> Option<Value> {
        self.layer.preview().expect("a preview").source.clone()
    }

    /// Commits what `args` draft; the entry of the history.
    fn play(&mut self, args: Value) -> u64 {
        self.layer.set_settle(std::time::Duration::ZERO);
        let id = self.look(args);
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        let done = self.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
        self.layer.store().log.last().unwrap().order
    }

    fn turn(&mut self, moves: &[i64]) -> u64 {
        self.play(json::object([("draft", recipe(moves))]))
    }

    /// Commits the first `take` turns of the draft, which the solver says before it.
    fn begin(&mut self, take: i64) {
        let of = Value::Int(self.layer.revision().workspace as i64);
        let said = json::object([("making", json::object([("take", Value::Int(take))])), ("of", of)]);
        self.write(EDIT, edit("Core", said));
        let whole = self.look(preview());
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, whole).unwrap();
        let part = json::object([("first", Value::Int(take)), ("preview", Value::Int(whole as i64))]);
        self.play(json::object([("draft", json::object([("part", part)]))]));
    }

    fn turn_back(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).unwrap();
        let answer = self.call("session.undo", json::object([("hint", hint.to_json())]));
        assert_eq!(answer.status.code(), None, "{:?}", answer.status);
    }

    /// What the history answers for `save` at the entry `last`, or for the entries `first` to `last`.
    fn save_of(&mut self, last: u64, first: Option<u64>) -> Value {
        let page = [("history", text("moves")), ("limit", Value::Int(1)), ("before", Value::Null), ("at", Value::Null)];
        let at = self.layer.history_page(&json::object(page)).unwrap().get("reading").unwrap().clone();
        let asked =
            [("history", text("moves")), ("at", at), ("entry", Value::Int(last as i64)), ("action", text("save"))];
        let Value::Object(mut asked) = json::object(asked) else { unreachable!() };
        asked.extend(first.map(|first| ("from".to_owned(), Value::Int(first as i64))));
        self.layer.history_action(&Value::Object(asked)).unwrap()
    }

    fn saved(&self, name: &str) -> Macro {
        Macro::from_payload(&self.layer.record(&macro_record(name)).expect("the macro").payload).unwrap()
    }
}

/// Never: a program's word becomes the solver's own by a look at it, a replaced phase, a tile and a note, the history or a
/// new name. Its label and its block are the same before and after, also in the next opening.
#[test]
fn a_programs_word_stays_the_programs_by_every_way_to_it() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, 8], &tool);
    f.write(EDIT, edit("Core", stored("tool")));
    f.write(MACRO_SAVE_ROW, save("tooled", stored(CORE)));
    f.shown();
    let label = f.label();
    assert_eq!(label.as_ref().and_then(|label| label.get("producer")), Some(&text("program")));

    // A look at it alone, and its commit.
    f.look(alone("tooled", 1));
    assert_eq!(f.label(), label, "a look");
    let entry = f.play(alone("tooled", 1));
    assert_eq!(f.layer.store().log.last().unwrap().block.as_deref(), Some(&*tool), "the commit of a look");
    // In a phase's place.
    f.write(EDIT, edit("Core", typed("word[4]")));
    f.write(REPLACE, replace("Core", revision("tooled", 1)));
    assert_eq!(f.shown().1, [7, 8]);
    assert_eq!(f.label(), label, "a replaced phase");
    // With a tile and a note.
    f.write(NOTE, note(revision("tooled", 1), Some((5, 2)), "mine"));
    assert_eq!(f.block("macro/tooled"), tool);
    f.look(alone("tooled", 1));
    assert_eq!(f.label(), label, "a note");
    // From the history, alone and among the solver's turns.
    f.write(MACRO_SAVE_ROW, save("again", entries(entry, entry)));
    assert_eq!(f.block("macro/again"), tool);
    f.look(alone("again", 1));
    assert_eq!(f.label(), label, "the history");
    let last = f.turn(&[5]);
    f.write(MACRO_SAVE_ROW, save("both", entries(entry, last)));
    assert_eq!((f.saved("both").letters, f.block("macro/both")), (vec![7, 8, 5], &*manual(&[&tool])));
    f.look(alone("both", 1));
    let mixed = f.label().expect("the program's part");
    assert_eq!(mixed.get("classes").and_then(Value::as_array), Some(&[text("built_in"), text("own")][..]));
    // Under a new name, by its letters.
    f.write(MACRO_SAVE_ROW, save("mine", recipe(&[7, 8])));
    assert_eq!(f.block("macro/mine"), tool);

    let mut again = reopened(f.layer.store().clone());
    for name in ["tooled", "again", "mine"] {
        again.look(alone(name, 1));
        assert_eq!(again.label(), label, "{name} in the next opening");
    }
    again.look(alone("both", 1));
    assert_eq!(again.label(), Some(mixed));
}

/// A preview says that a program read the state when any part of its word came from one (owner, 31 December 2026, Q9.5): a
/// saved macro of it, a macro of several entries of the history, a draft of several records, and the entry that such a word
/// became, also in the next opening.
#[test]
fn a_word_with_a_part_of_a_program_that_read_the_state_always_says_so() {
    let says = |f: &Fixture, what: &str| {
        let label = f.label().unwrap_or_else(|| panic!("{what}: a label"));
        assert_eq!(label.get("read_state"), Some(&Value::Bool(true)), "{what}: {}", label.canonical());
    };
    let mut f = fixture();
    let tool = program_that(Author::BuiltIn, true);
    f.keep("tool", &[7, 8], &tool);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    f.look(alone("tooled", 1));
    says(&f, "a saved macro");
    let entry = f.play(alone("tooled", 1));
    let last = f.turn(&[5]);
    f.write(MACRO_SAVE_ROW, save("both", entries(entry, last)));
    f.look(alone("both", 1));
    says(&f, "a macro of two entries");
    // A macro of that macro and a turn: the program is two blocks deep.
    let entry = f.play(alone("both", 1));
    let last = f.turn(&[6]);
    f.write(MACRO_SAVE_ROW, save("deep", entries(entry, last)));
    f.look(alone("deep", 1));
    says(&f, "a macro of a macro");
    f.write(EDIT, edit("Prepare", typed("word[4]")));
    f.write(ADD, add("Core", revision("both", 1)));
    f.write(ADD, add("Core", typed("word[3]")));
    f.shown();
    says(&f, "a draft of several words");

    let again = |f: &mut Fixture, what: &str| {
        let page = [("history", text("moves")), ("limit", Value::Int(1)), ("before", Value::Null), ("at", Value::Null)];
        let at = f.layer.history_page(&json::object(page)).unwrap().get("reading").unwrap().clone();
        let asked =
            [("history", text("moves")), ("at", at), ("entry", Value::Int(entry as i64)), ("action", text("preview"))];
        let action = f.layer.history_action(&json::object(asked)).unwrap();
        f.look(action.get("args").unwrap_or_else(|| panic!("{}", action.canonical())).clone());
        says(f, what);
    };
    again(&mut f, "the entry of the history");
    let mut next = reopened(f.layer.store().clone());
    for name in ["tooled", "both", "deep"] {
        next.look(alone(name, 1));
        says(&next, &format!("{name} in the next opening"));
    }
    again(&mut next, "the entry in the next opening");

    // The solver's own words, and those of a program that read nothing, say nothing of it.
    let mut f = fixture();
    f.keep("tool", &[7, 8], &program(Author::BuiltIn));
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    let entry = f.play(alone("tooled", 1));
    let last = f.turn(&[5]);
    f.write(MACRO_SAVE_ROW, save("both", entries(entry, last)));
    f.look(alone("both", 1));
    assert_eq!(f.label().expect("the program's part").get("read_state"), None);
}

/// Never: letters that are read from a program's macro, turn by turn, and typed again become the solver's own. The page
/// names the cell and the turn of each letter, in order, and is refused once the macro has another version.
#[test]
fn turns_read_from_a_programs_macro_stay_the_programs() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, -8, 1200], &tool);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    let mut f = reopened(f.layer.store().clone());
    let page = |f: &mut Fixture, version: i64, after: i64| {
        let asked = [("macro", revision("tooled", version)), ("after", Value::Int(after)), ("limit", Value::Int(2))];
        f.layer.macro_word(&json::object(asked))
    };
    let first = page(&mut f, 1, 0).unwrap();
    let turn = |letter: i64, cell: i64, turn: &str| {
        json::object([("cell", Value::Int(cell)), ("letter", Value::Int(letter)), ("turn", text(turn))])
    };
    let turns = |page: &Value| page.get("turns").and_then(Value::as_array).unwrap().to_vec();
    assert_eq!(turns(&first), [turn(7, 3, "(ad)(bc)"), turn(-8, 3, "(abc)")], "one row for each letter");
    assert_eq!((first.get("next"), first.get("length")), (Some(&Value::Int(2)), Some(&Value::Int(3))));
    let last = page(&mut f, 1, 2).unwrap();
    assert_eq!((turns(&last), last.get("next")), (vec![turn(1200, 599, "(acb)")], Some(&Value::Null)));
    assert_eq!(page(&mut f, 1, 3).unwrap_err().code, code::ARGUMENT_FORM);

    f.write(EDIT, edit("Core", typed("word[7, -8, 1200]")));
    f.shown();
    let label = f.label().expect("the program's label");
    assert_eq!(label.get("producer"), Some(&text("program")));
    f.write(MACRO_SAVE_ROW, save("tooled", recipe(&[1])));
    assert_eq!(page(&mut f, 1, 0).unwrap_err().code, code::REVISION_CHANGED);
    assert_eq!(turns(&page(&mut f, 2, 0).unwrap()), [turn(1, 0, "(ad)(bc)")]);
}

/// Never: letters that were read from a macro that somebody else than the solver had a part in are the solver's own once the
/// session was opened again. The list is kept with the session, once for each macro, and a word of the solver's is not on it.
#[test]
fn turns_read_from_a_macro_stay_its_makers_after_a_reopen() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, -8, 1200], &tool);
    f.keep("mixed", &[7, 9], &manual(&[&tool]));
    f.keep("mine", &[5, 6], &manual(&[]));
    let read = |f: &mut Fixture, name: &str| {
        let asked = [("macro", revision(name, 1)), ("after", Value::Int(0)), ("limit", Value::Int(8))];
        f.layer.macro_word(&json::object(asked)).unwrap()
    };
    for name in ["tool", "mixed", "mine"] {
        f.write(MACRO_SAVE_ROW, save(name, stored(name)));
        read(&mut f, name);
    }
    let handed = f.layer.store().handed.clone();
    assert!(!handed.is_empty(), "it is written down");
    read(&mut f, "tool");
    assert_eq!(f.layer.store().handed, handed, "and once");

    let mut again = reopened(f.layer.store().clone());
    let mut typed = |letters: &[i64]| {
        again.look(json::object([("draft", recipe(letters))]));
        (again.label(), again.layer.preview().unwrap().origin.clone())
    };
    let producer = |label: Option<Value>| label.and_then(|label| label.get("producer").cloned());
    assert_eq!(producer(typed(&[7, -8, 1200]).0), Some(text("program")));
    assert_eq!(typed(&[7, 9]).1, None, "whose the mixed one is, is not known, as before the reopen");
    assert_eq!(typed(&[5, 6]), (None, Some(Origin::Typed)));
}

/// Never: letters that only the library knows as a program's are saved as the solver's own. Nothing was committed and no
/// run of this opening gave them, so no other list has them.
#[test]
fn a_new_name_for_a_programs_macro_keeps_its_block_after_a_reopen() {
    let mut f = fixture();
    let tool = program(Author::BuiltIn);
    f.keep("tool", &[7, 8], &tool);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    let mut again = reopened(f.layer.store().clone());
    again.write(MACRO_SAVE_ROW, save("mine", recipe(&[7, 8])));
    assert_eq!(again.block("macro/mine"), tool);
    // Another word is the solver's.
    again.write(MACRO_SAVE_ROW, save("other", recipe(&[7, 8, 9])));
    assert_eq!(again.block("macro/other"), manual(&[]));
    assert_eq!(open(again.layer.store().clone()).recovery(), None);
}

/// Never: a preview of a macro shows another version than the one asked for. The macro that changes meanwhile makes the
/// preview stale, and nothing takes its place.
#[test]
fn a_look_at_a_macro_shows_the_version_that_was_asked_for() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[3, -7, 12])));
    f.refused("operation.preview", alone("m", 1), code::REVISION_CHANGED);
    f.refused("operation.preview", alone("m", 3), code::REVISION_CHANGED);
    f.refused("operation.preview", alone("other", 1), code::NAMED_OBJECT_INVALID);
    assert!(f.layer.preview().is_none());
    let id = f.look(alone("m", 2));
    assert_eq!(f.letters_shown(), [3, -7, 12]);
    let pin = f.pin("macro/m");
    assert_eq!(f.layer.preview().unwrap().resolved.as_ref().unwrap().reads, [pin]);
    HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[5])));
    let answer = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert_eq!(answer.status.code(), Some(code::REVISION_CHANGED), "{:?}", answer.status);
    // Committed and undone in one step, and noted as the macro.
    f.play(alone("m", 3));
    let origin = f.layer.store().notes.last_key_value().unwrap().1.origin.clone();
    assert_eq!(origin, Some(Origin::Macro { record: macro_record("m"), version: 3 }));
    f.turn_back();
    assert_eq!(f.layer.head_entry(), None);
    // The draft is another matter: a look does not touch it.
    assert!(f.layer.record(CORE).is_none());
}

/// The phase holds exactly the macro afterwards, and one step brings back what stood there.
#[test]
fn a_replaced_phase_holds_the_macro_alone_and_comes_back_in_one_step() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(EDIT, edit("Core", typed("word[4, 5]")));
    f.write(ADD, add("Core", revision("m", 1)));
    let before = f.layer.record(CORE).cloned();
    f.refused(REPLACE, replace("Core", revision("m", 2)), code::REVISION_CHANGED);
    f.refused(REPLACE, replace("Middle", revision("m", 1)), code::ARGUMENT_FORM);
    f.write(REPLACE, replace("Core", revision("m", 1)));
    assert_eq!(f.parts(), [f.pin("macro/m").to_json()]);
    assert_eq!(f.shown().1, [1, 2]);
    f.step(Direction::Undo);
    assert_eq!(f.layer.record(CORE).cloned(), before);
    f.step(Direction::Redo);
    let store = f.layer.store().clone();
    assert_eq!(reopened(store.clone()).shown().1, [1, 2]);
    // A journal in which the row keeps what stood there, or writes a word, is none that it makes.
    let pin = f.pin("macro/m").to_json();
    let word = json::object([("letters", letters(&[1, 2]))]);
    for parts in [vec![word.clone(), pin.clone()], vec![pin.clone(), pin], vec![word], vec![]] {
        let mut bad = store.clone();
        let payload = json::object([("parts", Value::Array(parts))]);
        let provenance = format!("{REPLACE}/{CORE}/{}", c600_command::digest(&payload));
        let write = bad.log.iter_mut().rev().find(|tx| tx.row == REPLACE).unwrap().record.as_mut().unwrap();
        write.value = Some(RecordValue { payload, provenance });
        assert_eq!(open(bad).recovery().map(|e| e.code), Some(code::UNADMITTED_JOURNAL_ACTION));
    }
}

/// Never: a tile or a note changes the macro's version or its content, or makes a draft or a preview that uses the macro
/// stale. A step takes the note back.
#[test]
fn a_note_leaves_the_macro_and_all_that_uses_it_as_they_are() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.write(ADD, add("Core", revision("m", 1)));
    f.call(SELECT, select(revision("m", 1)));
    let (pin, draft) = (f.pin("macro/m"), f.layer.record(CORE).cloned());
    let (id, _) = f.shown();
    HeadlessFrames::new().present(&mut f.shell, &mut f.layer, id).unwrap();
    f.write(NOTE, note(revision("m", 1), Some((9, 3)), "a three-cycle"));
    assert_eq!((f.pin("macro/m"), f.layer.record(CORE).cloned()), (pin.clone(), draft));
    assert!(f.layer.selected_macro().unwrap().is_ok());
    let done = f.call("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
    let held = |layer: &CommandLayer| layer.record("macro-note/m").map(|value| value.payload.clone());
    let first = held(&f.layer).expect("the note");
    assert_eq!(first.get("note"), Some(&text("a three-cycle")));
    // The next one takes its place, for the same macro at the same version.
    f.write(NOTE, note(revision("m", 1), None, "again"));
    assert_eq!(held(&f.layer).unwrap().get("tile"), Some(&Value::Null));
    f.step(Direction::Undo);
    assert_eq!(held(&f.layer).as_ref(), Some(&first));
    assert_eq!(f.pin("macro/m"), pin);
    let again = reopened(f.layer.store().clone());
    assert_eq!((held(&again.layer), again.pin("macro/m")), (Some(first), pin));
    // Another version of the macro is asked for by its own number, and a note has one form.
    f.refused(NOTE, note(revision("m", 2), None, "x"), code::REVISION_CHANGED);
    f.refused(NOTE, note(revision("other", 1), None, "x"), code::NAMED_OBJECT_INVALID);
    for tile in [(-1, 0), (16, 0), (0, -1), (0, 4)] {
        f.refused(NOTE, note(revision("m", 1), Some(tile), "x"), code::ARGUMENT_FORM);
    }
    f.refused(NOTE, note(revision("m", 1), None, &"x".repeat(1001)), code::ARGUMENT_FORM);
    let more = json::object([("label", text("x")), ("note", text("x")), ("tile", Value::Null)]);
    f.refused(NOTE, json::object([("macro", revision("m", 1)), ("metadata", more)]), code::ARGUMENT_FORM);
    // Only its row writes it.
    let set = [("payload", text("x")), ("provenance", text("x")), ("record", text("macro-note/m"))];
    f.refused(RECORD_ROW, json::object(set), code::ARGUMENT_FORM);
}

/// Never: a journal of today replays otherwise. `workspace.set` could write any name that no row had, so also one under
/// `macro-note/`: such a record stays as it is, and it is no note. A forged note does not replay.
#[test]
fn a_journal_from_before_the_notes_replays_as_it_did() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[1, 2])));
    f.keep("elsewhere", &[3], &manual(&[]));
    let mut store = f.layer.store().clone();
    store.log.last_mut().unwrap().record.as_mut().unwrap().name = "macro-note/m".into();
    let mut again = reopened(store);
    let old = again.layer.record("macro-note/m").cloned().expect("the record of before");
    assert_eq!(old.payload, letters(&[3]));
    assert_eq!(again.saved("m").letters, [1, 2], "an old macro reads without a note");
    // The row's first note takes its place, and a step brings it back.
    again.write(NOTE, note(revision("m", 1), Some((1, 1)), "x"));
    let store = again.layer.store().clone();
    again.step(Direction::Undo);
    assert_eq!(again.layer.record("macro-note/m"), Some(&old));
    assert_eq!(open(store.clone()).recovery(), None);

    let forge = |change: &dyn Fn(&mut c600_command::Transaction)| {
        let mut bad = store.clone();
        change(bad.log.last_mut().unwrap());
        open(bad).recovery().map(|error| error.code)
    };
    let refused = Some(code::UNADMITTED_JOURNAL_ACTION);
    assert_eq!(forge(&|tx| tx.row = RECORD_ROW.into()), refused, "a note by another row");
    assert_eq!(forge(&|tx| tx.caller = Caller::Runtime { run: "r".into() }), refused, "a run's note");
    assert_eq!(forge(&|tx| tx.record.as_mut().unwrap().name = "macro-note/n".into()), refused, "a note of no macro");
    assert_eq!(forge(&|tx| tx.record.as_mut().unwrap().name = "macro/m".into()), refused, "a note as the macro");
    let payload = |tx: &mut c600_command::Transaction, payload: Value| {
        tx.record.as_mut().unwrap().value.as_mut().unwrap().payload = payload;
    };
    assert_eq!(forge(&|tx| payload(tx, text("x"))), refused, "another form");
}

/// One entry, or entries in a row, as a macro: their letters in order, their source and, for the solver's turns, their own
/// block. The history says which row saves them, and an undone branch is as good as the one that stands.
#[test]
fn entries_of_the_history_are_saved_with_what_they_are() {
    let mut f = fixture();
    let first = f.turn(&[1, 2]);
    let second = f.turn(&[3]);
    let last = f.turn(&[-5, 9]);
    let action = f.save_of(last, Some(first));
    assert_eq!(action.get("row"), Some(&text(MACRO_SAVE_ROW)), "{}", action.canonical());
    assert_eq!(action.get("confirm"), Some(&Value::Bool(true)));
    assert_eq!(action.get("args"), Some(&json::object([("word", entries(first, last))])));
    f.write(MACRO_SAVE_ROW, save("run", entries(first, last)));
    let saved = f.saved("run");
    assert_eq!(
        (&*saved.letters, saved.source, f.block("macro/run")),
        (&[1, 2, 3, -5, 9][..], entries(first, last), &*manual(&[]))
    );
    let one = f.save_of(second, None);
    assert_eq!(one.get("args"), Some(&json::object([("word", entries(second, second))])));
    f.write(MACRO_SAVE_ROW, save("one", entries(second, second)));
    assert_eq!(f.saved("one").letters, [3]);

    // An entry that another one replaced still has its word, but none of them follow each other over the fork.
    for _ in 0..2 {
        f.turn_back();
    }
    let other = f.turn(&[11]);
    f.write(MACRO_SAVE_ROW, save("old", entries(second, second)));
    f.refused(MACRO_SAVE_ROW, save("x", entries(second, other)), code::NAMED_OBJECT_INVALID);
    f.refused(MACRO_SAVE_ROW, save("x", entries(other, first)), code::NAMED_OBJECT_INVALID);
    f.refused(MACRO_SAVE_ROW, save("x", entries(0, first)), code::NAMED_OBJECT_INVALID);
    f.refused(MACRO_SAVE_ROW, save("x", entries(first, 999)), code::NAMED_OBJECT_INVALID);
    assert!(f.save_of(other, Some(second)).get("unavailable").is_some());

    // The replay reads the same entries.
    let store = f.layer.store().clone();
    assert_eq!(open(store.clone()).recovery(), None);
    let forged = |change: &dyn Fn(&mut RecordValue)| {
        let mut bad = store.clone();
        change(bad.log.last_mut().unwrap().record.as_mut().unwrap().value.as_mut().unwrap());
        open(bad).recovery().map(|error| error.code)
    };
    let source = |value: &mut RecordValue, source: Value| {
        let Value::Object(fields) = &mut value.payload else { unreachable!() };
        fields.insert("source".into(), source);
    };
    let refused = Some(code::UNADMITTED_JOURNAL_ACTION);
    assert_eq!(forged(&|value| source(value, entries(first, first))), refused, "other letters");
    assert_eq!(forged(&|value| source(value, entries(first, second))), refused, "more letters");
    assert_eq!(forged(&|value| value.provenance = "lost".into()), refused, "no block");
}

// ----- what is left of a program's word when its beginning was committed -----

/// The reader of a host whose policy admits every program's word, whoever wrote it.
struct Admits(Reader);

impl Provenance for Admits {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        self.0.check(block)
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.0.check(block)
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        self.0.parts(block)
    }

    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        self.0.assemble(target, source, parts)
    }
}

const PREPARE: &str = "solving/draft/prepare";
const CLEANUP: &str = "solving/draft/cleanup";

fn admitting() -> Fixture {
    let mut f = bare();
    f.layer.set_provenance(Box::new(Admits(Reader::default())));
    f
}

/// A session with the macro `tooled` of `block`, and it alone in Core.
fn with_word(moves: &[i64], block: &str) -> Fixture {
    let mut f = admitting();
    f.keep("tool", moves, block);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    f.write(ADD, add("Core", revision("tooled", 1)));
    f
}

/// What a word is called: the label, the origin and the mark of an import in its preview, and the block of its macro.
#[derive(Clone, Debug, PartialEq)]
struct Called {
    label: Option<Value>,
    origin: Option<Origin>,
    import: Option<Import>,
    block: String,
}

impl Fixture {
    /// The next opening of the solve, as it is now.
    fn next(&self) -> Fixture {
        let mut layer = open(self.layer.store().clone());
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Admits(Reader::default())));
        Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "next") }
    }

    /// What the draft is called, here and in the next opening, and the macro of the phase `record`. That one is saved in a
    /// copy, so that the library here learns nothing of it.
    #[track_caller]
    fn called_by(&mut self, record: &str) -> Called {
        let mut next = self.next();
        let [here, there] = [self, &mut next].map(|f| {
            f.look(preview());
            let shown = f.layer.preview().unwrap();
            (shown.source.clone(), shown.origin.clone(), shown.import)
        });
        assert_eq!(here, there, "in the next opening");
        next.write(MACRO_SAVE_ROW, save("copy", stored(record)));
        assert_eq!(open(next.layer.store().clone()).recovery(), None);
        let (label, origin, import) = here;
        Called { label, origin, import, block: next.block("macro/copy").to_owned() }
    }

    #[track_caller]
    fn called(&mut self) -> Called {
        self.called_by(CORE)
    }

    /// Writes the whole row of steps, as the window does: a step that stands by its place.
    #[track_caller]
    fn row(&mut self, there: &[Value], act: &[Value]) {
        let of = Value::Int(self.layer.revision().workspace as i64);
        let row = json::object([("act", Value::Array(act.to_vec())), ("there", Value::Array(there.to_vec()))]);
        let answer = self.call(EDIT, edit("Core", json::object([("of", of), ("row", row)])));
        assert!(matches!(answer.status, Status::Completed(_)), "{:?}", answer.status);
    }

    fn drafted(&self) -> [Vec<i64>; 3] {
        self.layer.current_draft().unwrap()
    }
}

fn at(place: i64) -> Value {
    Value::Int(place)
}

fn step(letter: i64) -> Value {
    json::object([("letters", letters(&[letter]))])
}

/// Never: what is left of a program's macro is the solver's own. Once its beginning is on the puzzle the rest has the label
/// and the block of the whole, when it is previewed, saved, committed, taken back and begun again, here and in the next
/// opening; and with a typed turn it is called what a whole word of the program with that turn is.
#[test]
fn what_a_beginning_leaves_of_a_programs_macro_is_the_programs() {
    for author in [Author::BuiltIn, Author::Own, Author::ForkedBuiltIn, Author::Imported] {
        let name = author.name();
        let tool = program_that(author, true);
        let mut f = with_word(&[7, 8, 9], &tool);
        let whole = f.called();
        assert_eq!(whole.block, tool, "{name}");
        // The same turns as a whole word of the same program, with the solver's turn behind them.
        let mut other = with_word(&[8, 9], &tool);
        other.write(ADD, add("Core", typed("word[5]")));
        let mixture = other.called();
        assert_eq!(mixture.block, manual(&[&tool]), "{name}");

        f.begin(1);
        assert_eq!(f.drafted()[1], [8, 9]);
        let rest = f.called();
        assert_eq!((&rest.label, &rest.block, rest.import), (&whole.label, &whole.block, None), "{name}");
        assert!(matches!(rest.origin, Some(Origin::Script { source: Some(_), .. })), "{name}: {:?}", rest.origin);
        f.write(ADD, add("Core", typed("word[5]")));
        assert_eq!(f.called(), mixture, "{name}: with a turn of the solver's");
        f.step(Direction::Undo);
        assert_eq!(f.called(), rest, "{name}: without it");
        // The macro that it was cut from has another word now, which is the solver's.
        f.write(MACRO_SAVE_ROW, save("tooled", recipe(&[1, 2])));
        assert_eq!(f.called(), rest, "{name}: after another version of the macro");

        f.play(preview());
        let committed = |f: &Fixture| f.layer.store().log.last().unwrap().block.clone();
        assert_eq!(committed(&f).as_deref(), Some(&*tool), "{name}: the commit");
        f.write(EDIT, edit("Core", stored("solving/draft")));
        assert_eq!(f.called(), rest, "{name}: taken back");
        f.begin(1);
        assert_eq!(committed(&f).as_deref(), Some(&*tool), "{name}: the next beginning");
        assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[9][..], rest.clone()), "{name}: the last turn");
        f.turn_back();
        assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[8, 9][..], rest), "{name}: the beginning undone");
    }
}

/// Never: the rest of a program's word loses its maker by a change of the row that leaves its turns in it: a bracket made
/// and opened, a turn of the solver's between them and out again, another order, or a way back over any of these.
#[test]
fn the_rest_of_a_programs_word_stays_the_programs_through_the_changes_of_the_row() {
    let tool = program(Author::BuiltIn);
    let mut f = with_word(&[7, 8, 9], &tool);
    f.begin(1);
    let rest = f.called();
    let label = rest.label.clone();
    assert_eq!(rest.block, tool);
    // A bracket: what undoes a turn of the program's is no turn of the solver's either.
    f.row(&[at(0)], &[at(1)]);
    assert_eq!(f.drafted(), [vec![8], vec![9], vec![-8]]);
    assert_eq!((f.called().label, f.called().block), (label.clone(), tool.clone()), "the last turn in the bracket");
    assert_eq!(f.called_by(PREPARE).block, tool);
    assert_eq!(f.called_by(CLEANUP).block, manual(&[&tool]), "a word undone is another word");
    f.step(Direction::Undo);
    assert_eq!(f.called(), rest);
    f.step(Direction::Redo);
    f.row(&[], &[at(0), at(1), at(2)]);
    assert_eq!((f.called().label, f.called().block), (label.clone(), manual(&[&tool])), "the bracket opened");
    f.row(&[], &[at(0), at(1)]);
    assert_eq!(f.called(), rest, "and what undid it taken out");
    // A turn of the solver's between them, and another order.
    f.row(&[], &[at(0), step(5), at(1)]);
    assert_eq!((f.called().label, f.called().block), (label.clone(), manual(&[&tool])), "a turn between them");
    f.row(&[], &[at(1), at(0), at(2)]);
    f.row(&[], &[at(1), at(2)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[8, 9][..], rest.clone()), "and out again");
    f.row(&[], &[at(1), at(0)]);
    assert_eq!(f.called().block, manual(&[&tool]), "the solver put them in another order");
    f.row(&[], &[at(1)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[8][..], rest.clone()), "one of them");
    for _ in 0..8 {
        f.step(Direction::Undo);
    }
    assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[8, 9][..], rest), "all the way back");
    f.turn_back();
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[7, 8, 9][..], tool));
}

/// Never: a turn that the solver typed is called a program's, because turns of a program's word stood in the row before it,
/// stand beside it, or were the same turns.
#[test]
fn a_typed_turn_is_never_called_the_programs_whose_word_was_cut() {
    let tool = program(Author::BuiltIn);
    let own = Called { label: None, origin: Some(Origin::Typed), import: None, block: manual(&[]) };
    let begun = || {
        let mut f = with_word(&[7, 8, 9], &tool);
        f.begin(1);
        f
    };
    let typed_word = |f: &mut Fixture, word: &str| f.write(EDIT, edit("Core", typed(word)));
    // The same turns, typed into the empty phase and in the place of the others.
    let mut f = begun();
    typed_word(&mut f, "word[]");
    typed_word(&mut f, "word[8, 9]");
    assert_eq!(f.called(), own, "typed after the rest was dropped");
    let mut f = begun();
    typed_word(&mut f, "word[8, 9]");
    assert_eq!(f.called(), own, "typed in the place of the rest");
    // In the row: in the place of a turn, and what is left when the program's turns are out.
    let mut f = begun();
    f.row(&[], &[at(1)]);
    f.row(&[], &[step(5)]);
    assert_eq!(f.called(), own, "a step replaced");
    let mut f = begun();
    f.row(&[], &[at(0), at(1), step(5), step(8)]);
    f.row(&[], &[at(1), at(2), at(3)]);
    f.row(&[], &[at(1), at(2)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[5, 8][..], own.clone()), "the same turn, typed");
    let mut f = begun();
    f.row(&[at(0)], &[at(1), step(8), step(5)]);
    f.row(&[], &[at(1), at(2), at(3)]);
    f.row(&[], &[at(1), at(2)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called()), (&[8, 5][..], own.clone()), "behind a bracket");
    // Before the rest, in the phase that it does not stand in, and after it behind a bracket.
    let mut f = begun();
    f.row(&[step(8)], &[at(0), at(1)]);
    assert_eq!(f.called_by(PREPARE).block, own.block, "a typed bracket");
    assert_eq!(f.called().block, tool, "and the rest inside it");
    f.write(EDIT, edit("Cleanup", typed("word[]")));
    f.write(EDIT, edit("Prepare", typed("word[9]")));
    assert_eq!((f.called_by(PREPARE).block, f.called().block), (own.block.clone(), tool.clone()), "typed into Prepare");
    let mut f = begun();
    f.row(&[at(0)], &[at(1)]);
    f.write(EDIT, edit("Cleanup", typed("word[]")));
    f.write(EDIT, edit("Cleanup", typed("word[-8]")));
    assert_eq!(f.called_by(CLEANUP).block, own.block, "typed into Cleanup");
    let mut f = begun();
    f.row(&[at(0)], &[at(1)]);
    f.row(&[at(0)], &[step(8)]);
    assert_eq!(
        (f.called().block, f.called_by(PREPARE).block),
        (own.block.clone(), tool.clone()),
        "typed in the bracket"
    );
    let mut f = begun();
    f.row(&[at(0)], &[at(1), step(5), step(9)]);
    f.row(&[at(0)], &[at(2), at(3)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[5, 9][..], own.block.clone()), "the last ones in it");
    // Of two equal turns beside each other the journal does not say which one was taken out: the program's stays.
    let mut f = begun();
    f.row(&[], &[at(0)]);
    f.write(EDIT, edit("Cleanup", typed("word[]")));
    f.row(&[step(8)], &[at(0)]);
    f.row(&[], &[at(0), at(1), at(2)]);
    f.row(&[], &[at(0), at(1)]);
    f.row(&[], &[at(1)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "one of two");
    // The rest of a word that the solver made has no other maker.
    let mut f = with_word(&[1, 2, 3], &manual(&[]));
    f.begin(1);
    assert_eq!(f.called(), own, "the solver's macro");
    typed_word(&mut f, "word[1, 2, 3]");
    f.begin(1);
    assert_eq!(f.called(), own, "the solver's typed word");
}

/// Never: the last row, taken back after its commit, is the solver's own where turns of a program's word were in it. The
/// window names Prepare for every row, also where that phase was committed before and its record holds what it was then.
#[test]
fn the_last_row_comes_back_as_the_programs_whichever_phase_names_it() {
    let tool = program(Author::BuiltIn);
    let edits: [(&str, fn(&mut Fixture)); 3] = [
        ("a turn added", |f| f.write(ADD, add("Core", typed("word[5]")))),
        ("a turn between them", |f| f.row(&[], &[at(0), step(5), at(1), at(2)])),
        ("a bracket", |f| f.row(&[at(0)], &[at(1), step(5)])),
    ];
    for (name, edited) in edits {
        for named in ["Prepare", "Core", "Cleanup"] {
            let mut f = with_word(&[7, 8, 9], &tool);
            f.write(EDIT, edit("Prepare", typed("word[8]")));
            f.write(EDIT, edit("Cleanup", typed("word[-8]")));
            f.begin(2);
            assert_eq!(f.drafted(), [vec![], vec![8, 9, -8], vec![]]);
            edited(&mut f);
            let (row, called) = (f.drafted(), f.called());
            assert_eq!(called.block, manual(&[&tool]), "{name}");
            for again in 0..2 {
                f.play(preview());
                assert_eq!(f.drafted(), [vec![], vec![], vec![]], "{name}");
                f.write(EDIT, edit(named, stored("solving/draft")));
                assert_eq!(f.drafted(), row, "{name}, by {named}, {again}");
                f.look(preview());
                let origin = f.layer.preview().unwrap().origin.clone();
                assert_eq!(
                    (f.label(), origin),
                    (called.label.clone(), called.origin.clone()),
                    "{name}, by {named}, {again}"
                );
                let mut next = f.next();
                next.look(preview());
                assert_eq!(next.label(), called.label, "{name}, by {named}, {again}, in the next opening");
            }
            f.write(MACRO_SAVE_ROW, save("row", stored(CORE)));
            assert_eq!(f.block("macro/row"), called.block, "{name}, by {named}");
            if !row[0].is_empty() {
                f.write(MACRO_SAVE_ROW, save("bracket", stored(PREPARE)));
                assert_eq!(f.block("macro/bracket"), tool, "{name}, by {named}");
            }
            f.row(&[at(0)], &[at(1)]);
            assert_eq!(f.called_by(PREPARE).block, tool, "{name}, by {named}, in a bracket then");
        }
    }
}

/// Never: the same in a solve in which an older build took the last row back with the turns of its beginning, which were on
/// the puzzle already.
#[test]
fn a_row_that_an_older_build_took_back_has_the_programs_turns_in_it() {
    let tool = program(Author::BuiltIn);
    let mut f = with_word(&[7, 8, 9], &tool);
    f.begin(1);
    f.write(ADD, add("Core", typed("word[5]")));
    let whole = f.layer.record(CORE).unwrap().payload.clone();
    f.begin(1);
    assert_eq!(f.drafted(), [vec![], vec![9, 5], vec![]]);
    f.play(preview());
    f.write(EDIT, edit("Prepare", stored("solving/draft")));
    let none = json::object([("parts", Value::Array(vec![]))]);
    for (record, payload) in [(CORE, whole), (PREPARE, none)] {
        let mut store = f.layer.store().clone();
        let write = store.log.last_mut().unwrap().record.as_mut().unwrap();
        let provenance = format!("{EDIT}/solving/draft/{}", c600_command::digest(&payload));
        (write.name, write.value) = (record.to_owned(), Some(RecordValue { payload, provenance }));
        let mut old = Fixture { layer: open(store), shell: Shell::new(Secret::fixed(SECRET), "old") }.next();
        assert_eq!(old.drafted(), [vec![], vec![8, 9, 5], vec![]], "{record}");
        assert_eq!(old.called().block, manual(&[&tool]), "{record}");
        old.row(&[], &[at(1), at(2)]);
        old.row(&[], &[at(0)]);
        assert_eq!((old.drafted()[1].as_slice(), old.called().block), (&[9][..], tool.clone()), "{record}");
    }
}

/// Never: a turn of a program's word is called typed, because the solver had typed the same turn into the bracket around it
/// or beside it and one of the two was taken out. The journal does not say which one, so the program's stays.
#[test]
fn of_equal_turns_the_programs_stays_when_a_bracket_is_about_it() {
    let tool = program(Author::BuiltIn);
    let around = |there: &[Value], act: &[Value]| {
        let mut f = with_word(&[7, 8, 9], &tool);
        f.begin(1);
        f.row(there, act);
        f
    };
    // The whole bracket taken out, alone, with a turn inside it, and with a turn put there.
    let bracket = || around(&[step(8), step(1)], &[at(0), at(1)]);
    let mut f = bracket();
    assert_eq!(f.drafted(), [vec![8, 1], vec![8, 9], vec![-1, -8]]);
    f.row(&[], &[at(2), at(3)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8, 9][..], tool.clone()), "the bracket out");
    let mut f = bracket();
    f.row(&[], &[at(2)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "and a turn inside it");
    let mut f = bracket();
    f.row(&[], &[at(2), step(5)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8, 5][..], manual(&[&tool])), "and one put there");
    // One of two equal turns beside each other, the typed one first: typed alone, or what a beginning left of a typed word.
    for prepare in [&["word[1]", "word[8]"][..], &["word[1, 8]"]] {
        let beside = |there: &[Value], act: &[Value]| {
            let mut f = with_word(&[7, 8, 9], &tool);
            f.begin(1);
            prepare.iter().for_each(|word| f.write(ADD, add("Prepare", typed(word))));
            f.begin(1);
            assert_eq!(f.drafted(), [vec![], vec![8, 8, 9], vec![]]);
            f.row(there, act);
            f
        };
        let mut f = beside(&[], &[at(0), at(1)]);
        f.row(&[], &[at(1)]);
        assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "{prepare:?}, alone");
        let mut f = beside(&[step(1)], &[at(0), at(1)]);
        assert_eq!(f.drafted(), [vec![1], vec![8, 8], vec![-1]]);
        f.row(&[at(0)], &[at(2)]);
        assert_eq!(
            (f.drafted()[1].as_slice(), f.called().block),
            (&[8][..], tool.clone()),
            "{prepare:?}, in a bracket"
        );
        let mut f = beside(&[at(0), at(1)], &[at(2)]);
        assert_eq!(f.drafted(), [vec![8, 8], vec![9], vec![-8, -8]]);
        f.row(&[at(1)], &[at(2)]);
        let prepared = f.called_by(PREPARE).block;
        assert_eq!((f.drafted()[0].as_slice(), prepared), (&[8][..], tool.clone()), "{prepare:?}, as a bracket");
        let mut f = beside(&[at(0)], &[at(1), at(2)]);
        assert_eq!(f.drafted(), [vec![8], vec![8, 9], vec![-8]]);
        f.row(&[], &[at(1)]);
        assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "{prepare:?}, out of it");
    }
    // The same beside letters that were read from the program's macro and typed.
    let mut f = admitting();
    f.keep("tool", &[7, 8, 9], &tool);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    let page = [("macro", revision("tooled", 1)), ("after", Value::Int(0)), ("limit", Value::Int(8))];
    f.layer.macro_word(&json::object(page)).unwrap();
    f.write(EDIT, edit("Core", typed("word[7, 8, 9]")));
    f.begin(1);
    assert_eq!(f.called().block, tool, "letters handed out");
    ["word[1]", "word[8]"].iter().for_each(|word| f.write(ADD, add("Prepare", typed(word))));
    f.begin(1);
    f.row(&[step(1)], &[at(0), at(1)]);
    f.row(&[at(0)], &[at(2)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "letters handed out");
    // And the program's first, before what a beginning left of a typed word.
    let mut f = with_word(&[7, 8, 9], &tool);
    f.write(EDIT, edit("Core", typed("word[7, 8, 9]")));
    f.begin(1);
    f.write(ADD, add("Prepare", revision("tooled", 1)));
    f.begin(1);
    assert_eq!(f.drafted(), [vec![], vec![8, 9, 8, 9], vec![]]);
    f.row(&[], &[at(0), at(2), at(3)]);
    f.row(&[], &[at(0), at(2)]);
    f.row(&[], &[at(0)]);
    assert_eq!((f.drafted()[1].as_slice(), f.called().block), (&[8][..], tool.clone()), "the program's first");
}

/// The same for every other word that is not the solver's: a kept word, a macro with a part of a program in it, letters that
/// were read from a program's macro and typed, and a word that is played backwards. A part of a word from a file is called
/// that, and never the file's whole word.
#[test]
fn what_a_beginning_leaves_of_any_word_of_another_maker_keeps_it() {
    let tool = program(Author::BuiltIn);
    let mut f = admitting();
    f.keep("tool", &[7, 8, 9], &tool);
    f.write(EDIT, edit("Core", stored("tool")));
    let whole = f.called();
    f.begin(2);
    assert_eq!((f.called().label, f.called().block), (whole.label.clone(), tool.clone()), "a kept word");

    let both = manual(&[&tool]);
    let mut f = admitting();
    f.keep("tool", &[7], &tool);
    f.keep("both", &[7, 8, 9], &both);
    f.write(MACRO_SAVE_ROW, save("tooled", stored("tool")));
    f.write(EDIT, edit("Core", stored("both")));
    let mixed = f.called();
    f.begin(1);
    assert_eq!((f.called().label, f.called().block), (mixed.label, both), "a word with a part of a program in it");

    let mut f = with_word(&[7, 8, 9], &tool);
    let read = |f: &mut Fixture, name: &str| {
        let asked = [("macro", revision(name, 1)), ("after", Value::Int(0)), ("limit", Value::Int(8))];
        f.layer.macro_word(&json::object(asked)).unwrap();
    };
    read(&mut f, "tooled");
    f.write(EDIT, edit("Core", typed("word[7, 8, 9]")));
    f.begin(1);
    assert_eq!((f.called().label, f.called().block), (whole.label.clone(), tool.clone()), "letters that were read");
    f.write(EDIT, edit("Core", typed("word[5, 7, 8, 9]")));
    f.begin(1);
    f.write(EDIT, edit("Cleanup", typed("word[4]")));
    assert_eq!(
        (f.called().label, f.called().block),
        (whole.label.clone(), tool.clone()),
        "behind a turn of the solver's"
    );

    // Prepare, Core and what undoes Prepare: the beginning ends inside the last.
    let mut f = with_word(&[7, 8, 9], &tool);
    f.write(EDIT, edit("Core", typed("word[5]")));
    f.write(ADD, add("Prepare", revision("tooled", 1)));
    f.write("operation.cleanup.from_prepare", preview());
    f.begin(5);
    assert_eq!(f.drafted()[1], [-8, -7]);
    assert_eq!((f.called().label, f.called().block), (whole.label, manual(&[&tool])), "a word undone");

    let file = block_text(&provenance::import(&contract(), b"a file"));
    let mut f = with_word(&[7, 8, 9], &file);
    let whole = f.called();
    assert_eq!((whole.import, &whole.block), (Some(Import::Whole), &file));
    f.begin(1);
    let rest = f.called();
    assert_eq!((rest.import, rest.block), (Some(Import::Parts), manual(&[&file])), "a part of a file's word");
    f.write(MACRO_SAVE_ROW, save("rest", stored(CORE)));
    read(&mut f, "rest");
    f.write(EDIT, edit("Cleanup", typed("word[5]")));
    f.play(preview());
    assert_eq!(f.layer.store().log.last().unwrap().block.as_deref(), Some(&*manual(&[&file])));
}

/// Never: the rest of a word whose maker the host does not read any more is called the solver's own, or cannot be made. The
/// letters are free, and nobody is said to have made them.
#[test]
fn the_rest_of_a_word_whose_maker_is_not_read_any_more_can_be_made() {
    struct Forgets(Admits);
    impl Provenance for Forgets {
        fn check(&self, block: &[u8]) -> Result<(), Error> {
            match String::from_utf8_lossy(block).contains("\"program\"") {
                true => Err(Error::new(code::PROVENANCE_INCOMPATIBLE, "of another contract")),
                false => self.0.check(block),
            }
        }

        fn admit(&self, block: &[u8]) -> Result<(), Error> {
            self.check(block)
        }

        fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
            self.0.assemble(target, source, parts)
        }
    }
    let tool = program(Author::BuiltIn);
    let mut f = with_word(&[7, 8, 9], &tool);
    f.begin(1);
    let mut f = f.next();
    f.layer.set_provenance(Box::new(Forgets(Admits(Reader::default()))));
    f.write(MACRO_SAVE_ROW, save("copy", stored(CORE)));
    assert_eq!(f.block("macro/copy"), tool);
    f.play(preview());
    let last = f.layer.store().log.last().unwrap();
    assert_eq!((last.block.as_deref(), &f.layer.store().notes[&last.order].origin), (None, &None));
    assert_eq!(f.drafted().concat(), [0; 0]);
}

/// Never: a practice copy that takes the draft along calls the rest of a program's word the solver's.
#[test]
fn a_practice_copy_takes_the_maker_of_the_rest_along() {
    let tool = program(Author::BuiltIn);
    let mut f = with_word(&[7, 8, 9], &tool);
    f.begin(1);
    let says = |f: &Fixture, word: &[i64]| {
        let handed = String::from_utf8(f.layer.carried_draft().handed).unwrap();
        let of = |line: &str| json::parse(line.as_bytes()).ok()?.get("block")?.as_str().map(str::to_owned);
        let word = literal_digest(Alphabet::Full, word);
        handed.lines().filter(|line| line.contains(&word)).filter_map(of).last()
    };
    assert_eq!(f.layer.carried_draft().words[1], [8, 9]);
    assert_eq!(says(&f, &[8, 9]).as_deref(), Some(&*tool));
    f.write(ADD, add("Core", typed("word[5]")));
    assert_eq!(says(&f, &[8, 9, 5]).as_deref(), Some(&*tool), "as of the program's macro with that turn");
}

/// Never: the page of a block hands out the turns of a word that a program had a part in. It names the macro by which the
/// solver carried the block, and the block goes where those turns take it.
#[test]
fn a_block_names_the_macro_that_carried_it_and_not_its_turns() {
    let mut f = with_word(&[7, 8, 9], &program(Author::BuiltIn));
    let slots = f.layer.kernel().slot_positions().to_vec();
    let (from, _) = f.layer.kernel().letter_pairs(7).unwrap();
    let place = Value::Int(slots[from[0] as usize].into());
    let places = json::object([("positions", Value::Array(vec![place])), ("mode", text("exact"))]);
    let mut done = |row: &str, args: Value| {
        let status = f.call(row, args).status;
        assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
    };
    done("block.add_home", places);
    let block = json::object([("record", text("block/home")), ("version", Value::Int(1))]);
    done("block.reference.set", json::object([("block", block), ("reference", revision("tooled", 1))]));
    let asked = [("block", text("home")), ("limit", Value::Int(5)), ("after", Value::Null), ("at", Value::Null)];
    let page = |f: &Fixture| f.layer.solve_block(&json::object(asked.clone())).unwrap();
    assert_eq!(page(&f).get("reference"), Some(&f.pin("macro/tooled").to_json()));
    assert_eq!(page(&f.next()), page(&f));
}

/// Never: the page of a block names a macro by a version that nothing finds any more. A word that was saved anew with other
/// turns is not the one that carried the block, and a step back that brings its turns again brings the name.
#[test]
fn a_block_names_no_word_that_is_gone() {
    let tool = program(Author::BuiltIn);
    let mut f = with_word(&[7, 8, 9], &tool);
    f.keep("own", &[7, 8], &tool);
    let slots = f.layer.kernel().slot_positions().to_vec();
    let place = Value::Int(slots[f.layer.kernel().letter_pairs(7).unwrap().0[0] as usize].into());
    let places = json::object([("positions", Value::Array(vec![place])), ("mode", text("exact"))]);
    let press = |f: &mut Fixture, row: &str, args: Value| {
        let status = f.call(row, args).status;
        assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
    };
    press(&mut f, "block.add_home", places);
    let carry = |f: &mut Fixture, reference: Value| {
        let version = Value::Int(f.layer.records()["block/home"].version as i64);
        let block = json::object([("record", text("block/home")), ("version", version)]);
        press(f, "block.reference.set", json::object([("block", block), ("reference", reference)]));
    };
    let asked = [("block", text("home")), ("limit", Value::Int(5)), ("after", Value::Null), ("at", Value::Null)];
    let named = |f: &Fixture| {
        let page = f.layer.solve_block(&json::object(asked.clone())).unwrap();
        assert_eq!(f.next().layer.solve_block(&json::object(asked.clone())).unwrap(), page);
        page.get("reference").unwrap().clone()
    };
    carry(&mut f, revision("tooled", 1));
    assert_eq!(named(&f), f.pin("macro/tooled").to_json());
    f.write(MACRO_SAVE_ROW, save("tooled", recipe(&[1, 2])));
    assert_eq!(named(&f), Value::Null, "the old version is named");
    f.step(Direction::Undo);
    let again = f.pin("macro/tooled");
    assert_eq!((named(&f), again.version), (again.to_json(), 3), "the same word has another version now");
    carry(&mut f, revision("tooled", 3));

    carry(&mut f, json::object([("record", text("own"))]));
    assert_eq!(named(&f), f.pin("own").to_json());
    f.keep("own", &[5], &tool);
    assert_eq!(named(&f), Value::Null, "a kept word that is another one is named");
}
