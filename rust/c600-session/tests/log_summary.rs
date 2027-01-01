//! `file.log.summary`: what a log file says of its solve before it is checked (ADR-D01.88; package P7-H1). What must never
//! happen:
//!
//! 1. A number that the file does not say, of a damaged log, a later one, an old one or one that goes on from an import:
//!    what is not known is null.
//! 2. Another count of steps or turns than the record of the same solve has.
//! 3. "Checked" at bytes that no check has seen.
//! 4. A script that runs, a document that opens or a file that changes because a log is summed up.

mod common;

use std::collections::BTreeMap;

use c600_command::documents::LOG_SUMMARY_ROW;
use c600_command::layer::solving::draft_ref;
use c600_command::{
    code, draft_args, Caller, CommandLayer, Direction, DocumentKind, Documents, HeadlessFrames, LogFormat, Provenance,
    Receipt, Secret, Shell, Status, Table, DESK_UNDO_ROW, LOG_CHECK_ROW, LOG_IMPORT_ROW, MACRO_SAVE_ROW,
    PARTIAL_UNDO_ROW, SCRAMBLE_ROW, SESSION_DOCUMENT,
};
use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
use c600_kernel::archive::gunzip;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_log::mpult::{self, NativeProfile};
use c600_log::{c600, notebooks, Author, Commit, Extension, Log, Macro, MoveAction, Origin, Script};
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, MemFiles, SharedDocuments};
use c600_session::JournalStore;

const LOG: &str = "solves/a.c600log";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn word(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

/// A session with its documents over files in memory.
struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    docs: SharedDocuments,
    files: MemFiles,
}

impl Solve {
    fn new() -> Solve {
        Solve::with(None)
    }

    fn with(profile: Option<NativeProfile>) -> Solve {
        let (k, secret, files) = (common::kernel(), || Secret::fixed([7; 32]), MemFiles::new());
        let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
        let history = store.history_reader();
        let mut docs = DocumentStore::new(k.clone(), Table::h08(), history, Box::new(files.clone()), "session.c600log");
        profile.into_iter().for_each(|profile| docs.set_native_profile(profile));
        let docs = SharedDocuments::new(docs);
        let mut layer =
            CommandLayer::new(k.clone(), Table::h08(), secret(), store, "s", k.solved(), ProtectedSet::none());
        layer.set_provenance(Box::new(Reader));
        layer.set_documents(Box::new(docs.clone()));
        Solve { layer, shell: Shell::new(secret(), "solver"), frames: HeadlessFrames::new(), docs, files }
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which must land, and gives the action's order.
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let receipt = self.press(row, args);
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
        self.layer.position().order
    }

    fn execute(&mut self, args: Value) -> u64 {
        let Status::Running(id) = self.press("operation.preview", args).status else { panic!("no preview") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.done("operation.execute", json::object([("preview", number(id))]))
    }

    fn turn(&mut self, letters: &[i64]) -> u64 {
        self.execute(draft_args(&word(letters)))
    }

    fn empty(&mut self) {
        let nothing = json::object([("text", text("word[]"))]);
        self.done("operation.phase.edit", json::object([("phase", text("Core")), ("word", nothing)]));
    }

    /// Puts a scramble of three turns in the draft, in place of what stands there.
    fn stage(&mut self, seed: i64) {
        self.empty();
        let args = [("seed", Value::Int(seed)), ("length", Value::Int(3)), ("phase", text("Core"))];
        self.done(SCRAMBLE_ROW, json::object(args));
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.done(row, json::object([("hint", hint.to_json())]));
    }

    /// Takes the last step of the desk back.
    fn unmake(&mut self) {
        let hint = self.layer.desk_hint(Direction::Undo).expect("a target");
        self.done(DESK_UNDO_ROW, json::object([("hint", hint.to_json())]));
    }

    fn inside(&mut self, entry: u64, keep: u64) {
        self.done(PARTIAL_UNDO_ROW, json::object([("entry", number(entry)), ("move", number(keep))]));
    }

    fn mark(&mut self, name: &str) {
        let revision = self.layer.revision().to_json();
        self.done("session.checkpoint.save", json::object([("name", text(name)), ("revision", revision)]));
    }

    fn back_to(&mut self, name: &str) {
        let at = json::object([("record", text(&format!("checkpoint/{name}"))), ("version", Value::Int(1))]);
        self.done("session.checkpoint.restore", json::object([("checkpoint", at), ("confirm", Value::Bool(true))]));
    }

    /// The solve's log as an export writes it.
    fn log(&mut self) -> Log {
        self.docs.export(LogFormat::Log, LOG).unwrap();
        c600_log::read(&self.files.get(LOG).unwrap()).unwrap()
    }

    /// What the export of the solve as it stands is summed up as, held against the record of the solve `solve`.
    fn as_its_record(&mut self, solve: u64, steps: u64, turns: u64) {
        self.docs.export(LogFormat::Log, LOG).unwrap();
        let says = self.docs.summary(LOG).unwrap();
        let record = self.layer.solve_record(solve).unwrap();
        let of = |name: &str| record.get(name).cloned();
        assert_eq!((says.get("steps"), says.get("turns")), (Some(&number(steps)), Some(&number(turns))), "{says:?}");
        assert_eq!((of("commits"), of("turns")), (Some(number(steps)), Some(number(turns))));
        assert_eq!(says.get("puzzle").cloned(), of("puzzle"));
    }

    fn sum(&mut self, file: &str, bytes: &[u8]) -> Value {
        self.files.put(file, bytes);
        self.docs.summary(file).unwrap()
    }
}

/// The members of an answer that say something, but for the digest.
fn known(says: &Value) -> BTreeMap<String, String> {
    let fields = says.as_object().unwrap().iter();
    fields
        .filter(|(name, value)| *name != "sha256" && **value != Value::Null)
        .map(|(name, value)| (name.clone(), value.canonical()))
        .collect()
}

fn fields(expected: &[(&str, &str)]) -> BTreeMap<String, String> {
    expected.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect()
}

/// The steps and turns are those of the solve that stands, as its record counts them: through undo and redo, a step that is
/// half taken back, a mark, a scramble that was edited before it was committed, and another solve.
#[test]
fn a_summary_counts_as_the_record_of_the_solve_does() {
    let mut f = Solve::new();
    f.as_its_record(0, 0, 0);
    f.turn(&[1, 2]);
    f.as_its_record(0, 1, 2);
    f.stage(5);
    let solve = f.execute(json::object([("draft", draft_ref())]));
    f.as_its_record(solve, 0, 0);
    f.turn(&[1, 2, 4]);
    let entry = f.turn(&[7, 9, 11, 2]);
    f.as_its_record(solve, 2, 7);
    f.step(Direction::Undo);
    f.as_its_record(solve, 1, 3);
    f.step(Direction::Redo);
    f.inside(entry, 3);
    f.as_its_record(solve, 2, 6);
    f.inside(entry, 1);
    f.as_its_record(solve, 2, 4);
    f.step(Direction::Undo);
    f.as_its_record(solve, 2, 6);
    f.inside(entry, 0);
    f.as_its_record(solve, 1, 3);
    f.mark("here");
    f.turn(&[3]);
    f.turn(&[5, 6]);
    f.as_its_record(solve, 3, 6);
    // A step after the undo of another is on the line, and the undone one is not.
    f.step(Direction::Undo);
    f.turn(&[8]);
    f.as_its_record(solve, 3, 5);
    // Another solve on the same line.
    f.stage(6);
    let solve = f.execute(json::object([("draft", draft_ref())]));
    f.turn(&[1]);
    f.as_its_record(solve, 1, 1);
    let session = json::object([("confirm", Value::Bool(true)), ("session", text("s"))]);
    let solve = f.done("session.reset", session);
    f.as_its_record(solve, 0, 0);
    f.turn(&[2, 4]);
    f.as_its_record(solve, 1, 2);
}

/// After a return to a mark the line goes on from the marked step. Where the log has two steps that led to the marked state,
/// it does not say which of them it was.
#[test]
fn a_return_to_a_mark_goes_on_from_there_or_is_not_known() {
    let mut f = Solve::new();
    f.stage(5);
    let solve = f.execute(json::object([("draft", draft_ref())]));
    f.turn(&[1, 2, 4]);
    f.mark("here");
    f.turn(&[3]);
    f.back_to("here");
    f.as_its_record(solve, 1, 3);
    f.turn(&[5]);
    f.as_its_record(solve, 2, 4);

    f.turn(&[-5]);
    f.mark("twice");
    f.turn(&[7]);
    f.back_to("twice");
    f.docs.export(LogFormat::Log, LOG).unwrap();
    let says = f.docs.summary(LOG).unwrap();
    assert_eq!((says.get("steps"), says.get("turns")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(says.get("puzzle"), Some(&text("jumble-off")));
}

/// A turn is a scramble when its word is one that stands in the draft: also when it was put there after the mark that the
/// solver went back to, and no longer when the draft was emptied or an undo took it out again.
#[test]
fn a_scramble_is_the_one_that_stands_in_the_draft() {
    let mut f = Solve::new();
    f.turn(&[1, 2]);
    f.mark("here");
    f.turn(&[3]);
    f.stage(5);
    let letters: Vec<i64> = f.layer.current_draft().unwrap().concat();
    f.back_to("here");
    let solve = f.execute(json::object([("draft", draft_ref())]));
    f.turn(&[4]);
    f.as_its_record(solve, 1, 1);

    f.empty();
    f.turn(&letters);
    f.as_its_record(solve, 2, 4);
    f.stage(5);
    f.unmake();
    f.turn(&letters);
    f.as_its_record(solve, 3, 7);
    f.stage(5);
    let solve = f.turn(&letters);
    f.as_its_record(solve, 0, 0);
}

/// What a log of another hand or of an earlier build says is counted as in the record too: a commit of no turns is no step; a
/// word is a scramble only where its commit's note says so of just this word, or where, as in a log whose steps have the
/// draft, the scramble's own row staged it.
#[test]
fn a_log_of_another_hand_is_counted_as_the_record_counts() {
    let mut f = Solve::new();
    f.stage(5);
    f.execute(json::object([("draft", draft_ref())]));
    f.turn(&[4, 5]);
    let whole = f.log();
    let mut counts = |log: &Log| {
        let says = f.sum(LOG, &c600_log::write(log).unwrap());
        [says.get("steps").and_then(Value::as_i64), says.get("turns").and_then(Value::as_i64)]
    };
    let commits = |change: &dyn Fn(usize, &mut Commit)| {
        let mut log = whole.clone();
        let all = log.moves.iter_mut().filter_map(|entry| match &mut entry.action {
            MoveAction::Commit(commit) => Some(commit),
            _ => None,
        });
        all.enumerate().for_each(|(at, commit)| change(at, commit));
        log
    };
    let MoveAction::Commit(scramble) = &whole.moves[0].action else { panic!("the scramble is the first step") };
    assert_eq!(scramble.note, "scramble c600-scramble-1 of 3 turns, seed 5");
    let step = [Some(1), Some(2)];
    assert_eq!(counts(&whole), step);
    assert_eq!(counts(&commits(&|_, commit| commit.primitive_count = 0)), [Some(0), Some(0)]);
    let noted = |note: &str| commits(&|at, commit| commit.note = if at == 0 { note.to_owned() } else { String::new() });
    assert_eq!(counts(&noted("mine; scramble c600-scramble-1 of 3 turns, seed 5")), step);
    for other in ["", "scramble", "scramble c600-scramble-1 of 4 turns, seed 5", "a scramble of 3 turns, seed 5"] {
        assert_eq!(counts(&noted(other)), [Some(2), Some(5)], "{other}");
    }

    let staged = |row: &str| {
        let mut log = noted("");
        let last = log.moves.iter().rposition(|entry| matches!(entry.action, MoveAction::Workspace(_))).unwrap();
        let mut draft = log.moves[last].clone();
        let MoveAction::Workspace(step) = &mut draft.action else { panic!("no step") };
        let Value::Object(fields) = &mut step.value else { panic!("a step has fields") };
        fields.insert("row".to_owned(), text(row));
        (draft.id, step.parent) = ("draft".to_owned(), None);
        let MoveAction::Commit(commit) = &mut log.moves[0].action else { panic!("the scramble is the first step") };
        commit.parent = Some("draft".to_owned());
        log.moves.insert(0, draft);
        log
    };
    assert_eq!(counts(&staged(SCRAMBLE_ROW)), step);
    assert_eq!(counts(&staged("operation.phase.edit")), [Some(2), Some(5)]);
}

/// What a solve was before its import, its log does not say, and nothing here says 0 for it.
#[test]
fn a_solve_that_goes_on_from_an_import_has_no_count() {
    let mut other = Solve::new();
    other.turn(&[1, 2, 3]);
    other.log();
    let mut f = Solve::new();
    f.files.put(LOG, &other.files.get(LOG).unwrap());
    let checked = f.docs.check(LOG).unwrap();
    let checked = json::object(["file", "sha256"].map(|name| (name, checked.get(name).unwrap().clone())));
    f.done(LOG_IMPORT_ROW, json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    f.turn(&[4]);
    f.log();
    let says = f.docs.summary(LOG).unwrap();
    assert_eq!((says.get("steps"), says.get("turns")), (Some(&Value::Null), Some(&Value::Null)), "{says:?}");
    f.stage(5);
    let solve = f.execute(json::object([("draft", draft_ref())]));
    f.turn(&[4]);
    f.as_its_record(solve, 1, 1);
}

/// The scripts of the log's own list, of its open documents and of its notebooks, each name once and no folder with it; its
/// macros; its puzzle.
#[test]
fn a_summary_names_the_scripts_and_counts_the_macros() {
    let mut f = Solve::new();
    f.files.put("home/tools/ring-count.6cs", b"x");
    f.docs.open("home/tools/ring-count.6cs").unwrap();
    f.docs.create(DocumentKind::Script).unwrap();
    let mut book = Notebook::new("t").unwrap();
    for (at, module) in ["ring-count", "swap"].into_iter().enumerate() {
        let body = Body::Script { module: module.into(), text: "query {".into(), result: None };
        notebook::apply(&mut book, Edit::Insert { at, cell: Cell { id: module.into(), body, extra: Vec::new() } })
            .unwrap();
    }
    f.files.put("home/a.6nb", &notebook::write(&book));
    f.docs.open("home/a.6nb").unwrap();
    for name in ["one", "two"] {
        let word = json::object([("recipe", word(&[3, -7, 12]))]);
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        f.done(MACRO_SAVE_ROW, json::object(args));
    }
    // The name of a mark is the solver's own text, which no log has.
    f.mark("here");
    f.docs.save_as(SESSION_DOCUMENT, "solves/live.c600log").unwrap();
    let says = f.docs.summary("solves/live.c600log").unwrap();
    let expected = [
        ("left_out", "1"),
        ("macros", "2"),
        ("notebooks", "1"),
        ("pictures", "0"),
        ("puzzle", "\"jumble-off\""),
        ("scripts", r#"["swap","ring-count","untitled-1"]"#),
        ("steps", "0"),
        ("turns", "0"),
        ("unread", "[]"),
    ];
    let mut found = known(&says);
    // The documents stand in the log by their names.
    let mut names: Vec<String> = found["scripts"].trim_matches(['[', ']']).split(',').map(str::to_owned).collect();
    names.sort_by_key(|name| ["\"swap\"", "\"ring-count\"", "\"untitled-1\""].iter().position(|one| one == name));
    found.insert("scripts".into(), format!("[{}]", names.join(",")));
    assert_eq!(found, fields(&expected));

    // An undo takes the second macro away. The log's own lists count too.
    f.unmake();
    let mut log = f.log();
    log.scripts.push(Script::new("own", Author::Own, "query {"));
    let steps = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
    let (id, name, expansion) = ("m1".into(), "three".into(), c600_digest::sha256_hex(&1i32.to_le_bytes()));
    log.macros.push(Macro { id, name, author: Author::Own, steps, primitive_count: 1, expansion });
    let says = f.sum(LOG, &c600_log::write(&log).unwrap());
    let known_of = known(&says);
    assert!(known_of["scripts"].starts_with(r#"["own","#), "{known_of:?}");
    assert_eq!(known_of["macros"], "2", "one saved in the solve and one of the log's own list");

    // The notebooks that a log carries: their scripts have names too.
    log.scripts.clear();
    log.documents.clear();
    let data = b"a picture";
    let (name, caption) = ("red.png".to_owned(), String::new());
    let body = Body::Picture { name, sha256: c600_digest::sha256_hex(data), bytes: data.len() as u64, caption };
    let cell = Cell { id: "red".into(), body, extra: Vec::new() };
    notebook::apply(&mut book, Edit::Insert { at: 0, cell }).unwrap();
    let files: [(&str, &[u8]); 2] = [("a.6nb", &notebook::write(&book)), ("b.6nb", &notebook::write(&book))];
    let put = notebooks::put(&mut log, &files, &mut |n, _| [Ok(data.to_vec()), Err(String::new())][n].clone());
    assert_eq!(put.unwrap().left.len(), 1);
    let says = f.sum(LOG, &c600_log::write(&log).unwrap());
    let known = known(&says);
    assert_eq!((known["scripts"].as_str(), known["unread"].as_str()), (r#"["ring-count","swap"]"#, "[]"));
    assert_eq!((known["notebooks"].as_str(), known["pictures"].as_str()), ("2", "1"));
}

/// An extension that this build does not read has its name in the answer, and the rest of the log is known. One that must be
/// read leaves nothing known but its name.
#[test]
fn an_unknown_extension_is_named() {
    let mut f = Solve::new();
    f.turn(&[1, 2]);
    let mut log = f.log();
    let later = |name: &str, required| Extension {
        name: name.into(),
        required,
        value: json::object([("version", Value::Int(9))]),
    };
    log.extensions = vec![later("branches", false), later(notebooks::NAME, false)];
    let says = f.sum(LOG, &c600_log::write(&log).unwrap());
    let expected = [
        ("macros", "0"),
        ("puzzle", "\"jumble-off\""),
        ("scripts", "[]"),
        ("steps", "1"),
        ("turns", "2"),
        ("unread", r#"["branches","solve.notebooks"]"#),
    ];
    assert_eq!(known(&says), fields(&expected));

    // One of this build's own that is damaged.
    log.extensions = vec![Extension { name: notebooks::NAME.into(), required: false, value: Value::Int(3) }];
    let says = f.sum(LOG, &c600_log::write(&log).unwrap());
    assert_eq!(known(&says)["unread"], r#"["solve.notebooks"]"#);

    log.extensions = vec![later("locks", true), later(notebooks::NAME, false)];
    let bytes = c600_log::write(&log).unwrap();
    let says = f.sum(LOG, &bytes);
    assert_eq!(known(&says), fields(&[("unread", r#"["locks"]"#)]));
}

/// Of a log that is damaged at any place nothing is told.
#[test]
fn a_damaged_log_has_nothing_that_is_known() {
    let mut f = Solve::new();
    f.turn(&[1, 2]);
    f.log();
    let whole = f.files.get(LOG).unwrap();
    let mut damaged: Vec<Vec<u8>> = vec![Vec::new(), b"\0".to_vec(), b"{}".to_vec(), b"\x1f\x8b".to_vec()];
    for at in (0..whole.len()).step_by(whole.len() / 40) {
        damaged.push(whole[..at].to_vec());
        let mut one = whole.clone();
        one[at] ^= 1;
        damaged.push(one);
    }
    for name in [LOG, "solves/a.c600.json", "solves/a.c600.json.gz"] {
        for bytes in &damaged {
            let says = f.sum(name, bytes);
            assert_eq!(known(&says), BTreeMap::new(), "{name}: {} bytes", bytes.len());
            assert_eq!(says.as_object().unwrap().len(), 12, "every member is there");
            assert_eq!(f.files.get(name).as_ref(), Some(bytes));
        }
    }
    // A log of another model is not one of this puzzle.
    let mut log = c600_log::read(&whole).unwrap();
    log.identity.model_id = "0".repeat(64);
    let says = f.sum(LOG, &c600_log::write(&log).unwrap());
    assert!(!known(&says).contains_key("puzzle"), "{says:?}");
    // A file that no log has the name of, and one that is not there.
    f.files.put("solves/a.txt", &whole);
    assert_eq!(f.docs.summary("solves/a.txt").unwrap_err().code, code::ARGUMENT_FORM);
    assert!(f.docs.summary("solves/none.c600log").is_err());
}

fn fixture(name: &str) -> Vec<u8> {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../c600-log/tests/fixtures").join(name);
    std::fs::read(at).unwrap()
}

/// An old 0.4 log says its steps and turns, and has no word for the rest.
#[test]
fn an_old_log_says_only_what_it_has() {
    let (session, scramble) = (fixture("c600-session.c600.json.gz"), fixture("c600-scramble.c600.json"));
    let mut f = Solve::new();
    let of = |steps: &str, turns: &str| {
        fields(&[("puzzle", "\"jumble-off\""), ("steps", steps), ("turns", turns), ("unread", "[]")])
    };
    let says = f.sum("old/a.c600.json.gz", &session);
    assert_eq!(known(&says), of("3", "2282"));
    let plan = c600::check(&common::kernel(), &session).unwrap();
    assert_eq!((plan.events.len(), plan.primitive_count), (3, 2282));
    // The scramble of 30 turns is no step.
    let says = f.sum("old/b.c600.json", &scramble);
    assert_eq!(known(&says), of("1", "2"));
    // The same solves in the log of today.
    for (bytes, steps, turns) in [(&session, "3", "2282"), (&scramble, "1", "2")] {
        let log = c600::import(&common::kernel(), bytes).unwrap();
        assert!(matches!(log.origin, Origin::C600 { .. }));
        let known = known(&f.sum(LOG, &c600_log::write(&log).unwrap()));
        assert_eq!((known["steps"].as_str(), known["turns"].as_str()), (steps, turns));
    }
    // A step that does not say how many turns it has leaves the turns unknown, and the steps known.
    let odd =
        String::from_utf8(scramble).unwrap().replacen("\"primitive_count\":\"2\"", "\"primitive_count\":\"two\"", 1);
    let known = known(&f.sum("old/b.c600.json", odd.as_bytes()));
    assert_eq!((known.get("steps").map(String::as_str), known.get("turns")), (Some("1"), None));
    // Without the native profile an MPUlt log says nothing.
    let says = f.sum("old/c.log", b"MPUltimate v1 600-cell-Full 3 0 3\n");
    assert!(
        says.as_object().unwrap().iter().all(|(name, value)| name == "sha256" || *value == Value::Null),
        "{says:?}"
    );
}

/// An MPUlt log says its time too, but for one whose timer is 0: that is what an export writes when nobody knows the time.
#[test]
fn an_mpult_log_says_its_time_where_it_has_one() {
    let kernel = common::kernel();
    let profile = || {
        let bytes = mpult::profile_bytes(&fixture("mpult-profile.json.gz")).unwrap();
        NativeProfile::read(&kernel, &bytes).unwrap()
    };
    let mut f = Solve::with(Some(profile()));
    let of = |steps: usize, turns: u64, seconds: &[(&str, &str)]| {
        let (steps, turns) = (steps.to_string(), turns.to_string());
        let mut says = fields(&[("puzzle", "\"jumble-off\""), ("steps", &steps), ("turns", &turns), ("unread", "[]")]);
        says.extend(fields(seconds));
        says
    };
    let native = gunzip(&fixture("mpult-export.log.gz"), 1 << 20).unwrap();
    let plan = mpult::check(&kernel, &profile(), &native).unwrap();
    assert!(plan.events.len() > 1 && plan.shuffle == 0 && plan.timer == 12_000, "{}", plan.timer);
    let says = f.sum("old/a.log", &native);
    assert_eq!(known(&says), of(plan.events.len(), plan.primitive_count, &[("seconds", "12")]));
    // The scramble of 30 turns is no step here either.
    let log = c600::import(&kernel, &fixture("c600-scramble.c600.json")).unwrap();
    let log = c600_log::compile(&kernel, &c600_log::write(&log).unwrap());
    let native = mpult::export(&kernel, &profile(), &log, None).unwrap();
    assert_eq!(known(&f.sum("old/b.log", &native)), of(2, 2, &[]));
}

/// `checked` is null until a check of these very bytes has ended, and is then its result. The summary is a job of the row,
/// and changes neither the solve nor the documents nor a file.
#[test]
fn a_log_is_checked_only_when_a_check_of_its_bytes_has_ended() {
    let mut f = Solve::new();
    f.turn(&[1, 2]);
    let mut log = f.log();
    log.scripts.push(Script::new("never", Author::Own, "query {"));
    let good = c600_log::write(&log).unwrap();
    log.scripts.clear();
    let other = c600_log::write(&log).unwrap();
    let job = |f: &mut Solve, row: &str| {
        let started = f.press(row, json::object([("file", text(LOG))]));
        assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
        assert_eq!(f.layer.run_jobs(), 1);
        let ended = f.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        let Status::Completed(done) = ended.status else { panic!("{row}: {:?}", ended.status) };
        f.layer.document_result(&done.result.unwrap().digest).unwrap().clone()
    };
    f.files.put(LOG, &other);
    let before = (f.layer.revision().clone(), f.layer.position(), f.docs.with(|s| s.open_documents().len()));
    assert_eq!(job(&mut f, LOG_SUMMARY_ROW).get("checked"), Some(&Value::Null));
    assert_eq!(job(&mut f, LOG_CHECK_ROW).get("passed"), Some(&Value::Bool(true)));
    let says = job(&mut f, LOG_SUMMARY_ROW);
    let ended = |passed, problems| json::object([("passed", Value::Bool(passed)), ("problems", number(problems))]);
    assert_eq!(says.get("checked"), Some(&ended(true, 0)));
    assert_eq!(says.get("sha256"), Some(&text(&c600_digest::sha256_hex(&other))));
    // Other bytes in the file, whose script does not pass a check.
    f.files.put(LOG, &good);
    assert_eq!(job(&mut f, LOG_SUMMARY_ROW).get("checked"), Some(&Value::Null));
    let check = job(&mut f, LOG_CHECK_ROW);
    let found = check.get("problems").and_then(Value::as_array).unwrap().len() as u64;
    assert!(check.get("passed") == Some(&Value::Bool(false)) && found > 0, "{check:?}");
    assert_eq!(job(&mut f, LOG_SUMMARY_ROW).get("checked"), Some(&ended(false, found)));
    f.files.put(LOG, &other);
    assert_eq!(job(&mut f, LOG_SUMMARY_ROW).get("checked"), Some(&ended(true, 0)));
    assert_eq!(f.files.get(LOG), Some(other));
    let after = (f.layer.revision().clone(), f.layer.position(), f.docs.with(|s| s.open_documents().len()));
    assert_eq!(after, before);
}
