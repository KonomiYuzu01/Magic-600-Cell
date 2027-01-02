//! LP4-14's document service over the session store (ADR-D01.79 to .84 as revision 6's R-2 and R-3 amend them; draft):
//! the session's history converted into a log that compiles to the session's state; the live session saved at
//! `app.exit` with its open documents and the current preferences; opening and compiling a log, which change no live
//! state and bind a log only when its compile passed; and `file.log.import` through the command layer on the journal,
//! which needs a passed check of the file's current bytes, writes the recovery checkpoint, keeps the current
//! preferences and is undone by `session.undo`.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Barrier};
use std::time::{Duration, Instant};

use c600_command::{
    draft_args, CheckedFile, CommandLayer, Completion, CompletionKind, Direction, DocumentKind, Documents, Error,
    HeadlessFrames, JobEnd, LogFormat, Provenance, Receipt, RecordValue, RecordWrite, Secret, Shell, Stands, Status,
    Store, Table, Transaction, TransactionKind, DOCUMENT_COMPILE_ROW, DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, EXIT_ROW,
    LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW, MACRO_SAVE_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_editor::StageLimits;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_log::{CursorAction, DocumentIdentity, LayoutAction, Log, MoveAction};
use c600_module::fork::{versioned, Ingress, Kept, Stand, Stands as Modules};
use c600_session::disk::MemDisk;
use c600_session::documents::{
    session_log, Agreed, DocumentStore, Files, Folders, FsFiles, MemFiles, Place, Places, SharedDocuments,
};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];
const SESSION_FILE: &str = "sessions/s1.c600log";
const LOG_FILE: &str = "logs/a.c600log";
const LOG_SUFFIX: &str = ".c600log";
/// PS1.2's code for bytes that are no longer the checked ones.
const DIGEST_MISMATCH: &str = "PS1:input.digest_mismatch";

// Low-level filesystem tests have no document store. Reserve in their own isolated table.
trait FixtureFiles: Files + Sized {
    fn replace_fixture(&self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        let place = Places::default().acquire(self, name)?.unwrap();
        self.write_at(place, bytes, &mut || ())
    }

    fn create_fixture(&self, name: &str, bytes: &[u8]) -> Result<bool, Error> {
        let place = Places::default().acquire(self, name)?.unwrap();
        self.create(&place, bytes)
    }
}

impl<T: Files> FixtureFiles for T {}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    docs: SharedDocuments,
}

/// A session at the solved state on a fresh memory disk, with the document service over `files` installed and
/// `preferences` current.
fn fixture(files: &MemFiles, preferences: &str) -> Fixture {
    installed(files, preferences, None)
}

fn installed(files: &MemFiles, preferences: &str, own: Option<&MemFiles>) -> Fixture {
    arranged(files, |service| {
        service.set_preferences(Some(preferences.to_owned()));
        if let Some(own) = own {
            service.set_session_files(Box::new(own.clone()));
        }
    })
}

fn arranged(files: &MemFiles, arrange: impl FnOnce(&mut DocumentStore)) -> Fixture {
    let k = common::kernel();
    let store = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk takes a session");
    let reader = store.history_reader();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        Secret::fixed(SECRET),
        store,
        "s1",
        k.solved(),
        ProtectedSet::none(),
    );
    let mut service = DocumentStore::new(k, Table::h08(), reader, Box::new(files.clone()), SESSION_FILE);
    arrange(&mut service);
    let docs = SharedDocuments::new(service);
    layer.set_documents(Box::new(docs.clone()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new(), docs }
}

impl Fixture {
    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn commit(&mut self, letters: &[i64]) {
        let receipt = self.press("operation.preview", draft_args(&word(letters)));
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let receipt = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let receipt = self.press(row, json::object([("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
    }

    /// Runs a job row and answers the service's answer that its receipt names.
    fn job(&mut self, row: &str, args: Value) -> Value {
        let started = self.press(row, args);
        assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
        assert_eq!(self.layer.run_jobs(), 1);
        let receipt = self.layer.kernel_outcome(&c600_command::Caller::Shell, &started.command, &started.request);
        self.answer(&receipt)
    }

    fn answer(&self, receipt: &Receipt) -> Value {
        let Status::Completed(Completion { result: Some(result), .. }) = &receipt.status else {
            panic!("not completed: {:?}", receipt.status)
        };
        self.layer.document_result(&result.digest).expect("the answer is kept").clone()
    }

    fn digest(&self) -> String {
        self.layer.snapshot().digest().to_owned()
    }

    /// The labels' digest, the revision and the journal's length.
    fn live(&self) -> (String, c600_command::Revision, usize) {
        let transactions = self.layer.store().clone_history().transactions.len();
        (self.digest(), self.layer.revision().clone(), transactions)
    }
}

/// A session with a turn and a closed layer of locks.
fn locked(files: &MemFiles) -> Fixture {
    let mut f = fixture(files, "{}");
    f.commit(&[1]);
    let list = |places: &[i64]| Value::Array(places.iter().copied().map(Value::Int).collect());
    let holds = [("groups", list(&[])), ("orbits", list(&[])), ("pieces", list(&[])), ("places", list(&[7]))];
    let layer = [("holds", json::object(holds)), ("name", text("Cross")), ("on", Value::Bool(true))];
    let kept = f.press("protection.layer.save", json::object(layer));
    assert!(matches!(kept.status, Status::Completed(_)), "{:?}", kept.status);
    f
}

/// Never: a closed lock stays behind in an export and nobody says it. A caller that asks the solver first has the export
/// refused before anything is written, with the number of the locks, until it has their word for that too. Every other one
/// reads it in the answer. A log has the locks, and there is nothing to say.
#[test]
fn an_export_says_that_it_leaves_closed_locks_behind() {
    let files = MemFiles::new();
    let mut f = locked(&files);
    let export = |file: &str| {
        let format = if file.ends_with("log") { "c600log" } else { "c600" };
        let of = [("destination", text(file)), ("format", text(format)), ("history", text(SESSION_DOCUMENT))];
        json::object(of)
    };
    let says = |answer: Value| answer.get("closed_locks").and_then(Value::as_i64);
    assert_eq!(says(f.job(LOG_EXPORT_ROW, export("a.c600log"))), None);
    assert_eq!(says(f.job(LOG_EXPORT_ROW, export("a.c600"))), Some(1));

    let docs = f.docs.clone();
    let mut asked = |file: &str, replace: bool, without_locks: bool| {
        let receipt = docs.agreed(Agreed { replace, without_locks }, || f.press(LOG_EXPORT_ROW, export(file)));
        match receipt.status {
            Status::Refused(error) => {
                assert_eq!(error.code, c600_command::code::CONFIRMATION_REQUIRED, "{error:?}");
                Err(docs.with(|store| store.closed_locks()))
            }
            _ => {
                f.layer.run_jobs();
                let receipt = f.layer.kernel_outcome(&c600_command::Caller::Shell, &receipt.command, &receipt.request);
                Ok(says(f.answer(&receipt)))
            }
        }
    };
    assert_eq!(asked("b.c600", false, false), Err(1));
    assert_eq!(asked("b.c600", true, false), Err(1), "a yes to one question is none to the other");
    assert!(files.get("b.c600").is_none());
    assert_eq!(asked("b.c600", false, true), Ok(Some(1)));
    assert_eq!(asked("b.c600", false, true), Err(0), "the file is there, and that is the question");
    assert_eq!(asked("b.c600", true, true), Ok(Some(1)));
    assert_eq!(asked("b.c600log", false, false), Ok(None));

    let off = json::object([
        ("confirm", Value::Bool(true)),
        ("layer", json::object([("record", text("lock/1")), ("version", Value::Int(1))])),
        ("on", Value::Bool(false)),
    ]);
    f.press("protection.layer.switch", off);
    assert_eq!(says(f.job(LOG_EXPORT_ROW, export("c.c600"))), None, "an open one holds nothing");
}

/// Never: a solver cannot save or leave because a lock of their solve does not read, as one of a later version, or its log
/// shows the solve as open. The log has the lock as closed, and each answer says how many there are.
#[test]
fn a_lock_that_does_not_read_is_closed_in_the_log_and_keeps_nobody_from_leaving() {
    let files = MemFiles::new();
    let mut f = locked(&files);
    let last = f.layer.store().clone_history().transactions.last().unwrap().clone();
    let later = json::object([("holds", Value::Null), ("name", text("Evening")), ("on", Value::Bool(false))]);
    let value = RecordValue { payload: later, provenance: "protection.layer.save".into() };
    let records = vec![RecordWrite { name: "lock/2".into(), value: Some(value) }];
    let next = Transaction { order: last.order + 1, event: format!("{}-2", last.event), records, ..last };
    assert!(matches!(f.layer.store_mut().transact(&next), c600_command::Fate::Durable));
    let says = |answer: &Value, what: &str| answer.get(what).and_then(Value::as_i64);
    let export = |file: &str, format: &str| {
        let of = [("destination", text(file)), ("format", text(format)), ("history", text(SESSION_DOCUMENT))];
        json::object(of)
    };
    let answer = f.job(LOG_EXPORT_ROW, export("a.c600log", "c600log"));
    assert_eq!((says(&answer, "unread_locks"), says(&answer, "closed_locks")), (Some(1), None));
    let answer = f.job(LOG_EXPORT_ROW, export("a.c600", "c600"));
    assert_eq!(says(&answer, "closed_locks"), Some(2), "one that does not read holds every turn");
    let named = json::object([("destination", text("b.c600log")), ("document", text(SESSION_DOCUMENT))]);
    for (row, args) in [
        ("file.document.save", json::object([("document", text(SESSION_DOCUMENT))])),
        ("file.document.save_as", named),
        (EXIT_ROW, json::object([])),
    ] {
        let receipt = f.press(row, args);
        let answer = f.answer(&receipt);
        assert_eq!((says(&answer, "unread_locks"), answer.get("no_log")), (Some(1), None), "{row}");
        let bytes = files.get(answer.get("file").unwrap().as_str().unwrap()).unwrap();
        let log = c600_log::read(&bytes).unwrap();
        assert_eq!(log.workspace.get("unread_locks"), Some(&Value::Int(1)), "{row}");
        let layers: Vec<_> =
            log.solve.layers.iter().map(|(n, layer)| (*n, layer.on, layer.holds.places.len())).collect();
        assert_eq!(layers, [(1, true, 1), (2, true, 0)], "{row}");
        assert!(!String::from_utf8_lossy(&bytes).contains("Evening"), "{row}");
    }
}

/// What the journal holds, read through a reader of the same store.
trait CloneHistory {
    fn clone_history(&self) -> c600_command::History;
}

impl CloneHistory for JournalStore {
    fn clone_history(&self) -> c600_command::History {
        self.history_reader().history().expect("the journal holds the session")
    }
}

/// A compiled log's saved state, when its compile passed.
fn compiled_state(bytes: &[u8]) -> Option<String> {
    let compiled = c600_log::compile(&common::kernel(), bytes);
    compiled.passed().then(|| compiled.state().map(|s| s.digest().to_owned())).flatten()
}

/// LP4-14's conversion: commits, an undo, a new branch, an undo and a redo, and a protection change convert into a log
/// whose commits carry their legal witnesses, whose undo and redo are cursor moves and whose protection change is a
/// workspace node. The log compiles, every gate passed, to the session's state.
#[test]
fn the_session_history_converts_to_a_log_that_compiles_to_the_session_state() {
    let files = MemFiles::new();
    let mut f = fixture(&files, "{}");
    f.commit(&[1]);
    f.commit(&[2, 3]);
    f.step(Direction::Undo);
    f.commit(&[4]);
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    let receipt = f.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);

    let history = f.layer.store().clone_history();
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let kinds: Vec<&str> = log.moves.iter().map(|entry| entry.action.kind()).collect();
    assert_eq!(kinds, ["commit", "commit", "cursor", "commit", "cursor", "cursor", "workspace"]);
    let cursors: Vec<CursorAction> = log
        .moves
        .iter()
        .filter_map(|entry| match &entry.action {
            MoveAction::Cursor(cursor) => Some(cursor.action),
            _ => None,
        })
        .collect();
    assert_eq!(cursors, [CursorAction::Undo, CursorAction::Undo, CursorAction::Redo]);
    let bytes = c600_log::write(&log).unwrap();
    assert_eq!(compiled_state(&bytes), Some(f.digest()), "the log compiles to the session's state");
}

/// The records of these tests cite no provenance block that has to be read.
struct Unchecked;

impl Provenance for Unchecked {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

/// The log of a solve with several lines follows the solver to each step (ADR-D01.15, revision 7). Never: its cursor
/// stands on another step than the solver, so that an import would take over another state, or a way makes a turn there.
#[test]
fn a_log_follows_the_solver_between_the_lines() {
    let mut f = fixture(&MemFiles::new(), "{}");
    let commits = |log: &Log| log.moves.iter().filter(|entry| matches!(entry.action, MoveAction::Commit(_))).count();
    let looked = |f: &Fixture, turned: usize| {
        let log = session_log(&common::kernel(), &Table::h08(), &f.layer.store().clone_history()).unwrap();
        assert_eq!((log.saved.state.as_str(), commits(&log)), (f.digest().as_str(), turned));
        let bytes = c600_log::write(&log).unwrap();
        assert_eq!(compiled_state(&bytes), Some(f.digest()), "the log compiles to the session's state");
        log.saved.moves
    };
    let confirm = ("confirm", Value::Bool(true));
    let go = |f: &mut Fixture, row: &str, args: [(&str, Value); 2]| {
        let receipt = f.press(row, json::object(args));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
    };
    f.commit(&[1, 2]); // 1
    let parting = looked(&f, 1);
    f.commit(&[3]); // 2
    let left = looked(&f, 2);
    go(&mut f, "session.branch.open", [("at", Value::Int(1)), ("name", text("another way"))]); // 3
    assert_eq!(looked(&f, 2), parting);
    f.commit(&[4]); // 4
    let other = looked(&f, 3);
    go(&mut f, "session.branch.select", [confirm.clone(), ("head", Value::Int(2))]); // 5
    assert_eq!(looked(&f, 3), left);
    f.step(Direction::Undo);
    assert_eq!(looked(&f, 3), other, "the undo of a way goes back to where the solver stood");
    f.step(Direction::Undo);
    assert_eq!(looked(&f, 3), parting);
    f.step(Direction::Redo);
    f.step(Direction::Redo);
    assert_eq!(looked(&f, 3), left);
    f.step(Direction::Undo);
    go(&mut f, "session.branch.select", [confirm, ("head", Value::Int(0))]);
    assert_eq!(looked(&f, 3), None);
    f.commit(&[5]);
    looked(&f, 4);
}

/// Of the desk's history a log holds the results and not the steps (ADR-D01.14, ADR-D01.80). Never: an edit that was taken
/// back stands in the log, or a step of the desk moves the log's cursor.
#[test]
fn a_log_holds_what_the_desk_comes_to_and_none_of_its_steps() {
    let mut f = fixture(&MemFiles::new(), "{}");
    f.layer.set_provenance(Box::new(Unchecked));
    let kinds = |f: &Fixture| {
        let log = session_log(&common::kernel(), &Table::h08(), &f.layer.store().clone_history()).unwrap();
        let bytes = c600_log::write(&log).unwrap();
        assert_eq!(compiled_state(&bytes), Some(f.digest()), "the log compiles to the session's state");
        let nodes = log.moves.into_iter().map(|entry| match entry.action {
            MoveAction::Workspace(step) => (step.what, step.value),
            other => (other.kind().to_owned(), Value::Null),
        });
        nodes.collect::<Vec<_>>()
    };
    let names = |nodes: &[(String, Value)]| nodes.iter().map(|(what, _)| what.clone()).collect::<Vec<_>>();
    let write = |f: &mut Fixture, name: &str, letter: i64| {
        let args = [
            ("confirm", Value::Bool(true)),
            ("name", text(name)),
            ("word", json::object([("recipe", word(&[letter]))])),
        ];
        let receipt = f.press(MACRO_SAVE_ROW, json::object(args));
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    };
    let desk = |f: &mut Fixture, direction: Direction| {
        let hint = f.layer.desk_hint(direction).expect("a step of the desk");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let receipt = f.press(row, json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
        assert!(matches!(receipt.status, Status::Committed(_)), "{row}: {:?}", receipt.status);
    };

    f.commit(&[1]);
    write(&mut f, "one", 1);
    write(&mut f, "one", 2);
    write(&mut f, "two", 3);
    f.commit(&[2, 3]);
    desk(&mut f, Direction::Undo);
    let nodes = kinds(&f);
    assert_eq!(names(&nodes), ["commit", "commit", "workspace"]);
    let records = nodes[2].1.get("records").and_then(Value::as_array).unwrap();
    assert_eq!(records.len(), 1, "the record that was taken back does not stand there: {records:?}");
    let payload = records[0].get("value").and_then(|value| value.get("payload")).unwrap();
    assert_eq!(payload.get("name"), Some(&text("one")), "{records:?}");
    assert_eq!(payload.get("letters"), Some(&Value::Array(vec![Value::Int(2)])), "{records:?}");

    // A lock and its release: the lock stands in the log while it stands in the solve, and its end leaves no lock.
    let receipt = f.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    let nodes = kinds(&f);
    assert_eq!(names(&nodes), ["commit", "commit", "workspace", "protection"]);
    assert_eq!(nodes[3].1.get("orbits"), Some(&Value::Array(vec![Value::Int(0)])));
    let receipt =
        f.press("protection.orbit.unlock", json::object([("confirm", Value::Bool(true)), ("orbit", Value::Int(0))]));
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    let nodes = kinds(&f);
    assert_eq!(names(&nodes)[..3], ["commit", "commit", "workspace"]);
    assert!(nodes[3..].iter().all(|(_, value)| value.get("orbits") == Some(&Value::Array(vec![]))), "{nodes:?}");

    // Everything taken back, and the turns' own undo is the log's cursor as before.
    desk(&mut f, Direction::Undo);
    desk(&mut f, Direction::Undo);
    f.step(Direction::Undo);
    let nodes = names(&kinds(&f));
    assert_eq!(nodes[..3], ["commit", "commit", "cursor"]);
    assert!(!nodes.contains(&"workspace".to_owned()), "nothing of the desk stands: {nodes:?}");
}

/// ADR-D01.79: `app.exit` saves the live session at its file without a prompt, with every open document's contents,
/// a dirty one included, and the current preferences. The saved log compiles to the session's state.
#[test]
fn the_live_session_is_saved_at_exit_with_its_open_documents() {
    let files = MemFiles::new();
    let mut f = fixture(&files, r#"{"theme":"mine"}"#);
    f.commit(&[1, 2]);
    let created = f.press(DOCUMENT_NEW_ROW, json::object([("kind", text("script"))]));
    let id = f.answer(&created).get("document").and_then(Value::as_str).unwrap().to_owned();
    f.docs.with(|s| s.edit(&id, b"// a draft\n")).unwrap();

    let exit = f.press(EXIT_ROW, json::object([]));
    let Status::Completed(Completion { kind, .. }) = &exit.status else { panic!("{:?}", exit.status) };
    assert_eq!(*kind, CompletionKind::App);
    assert_eq!(f.answer(&exit).get("file"), Some(&text(SESSION_FILE)));
    let saved = files.get(SESSION_FILE).expect("the live session is saved");
    assert_eq!(compiled_state(&saved), Some(f.digest()));
    let log = c600_log::read(&saved).unwrap();
    assert_eq!(log.preferences.as_deref(), Some(r#"{"theme":"mine"}"#));
    assert_eq!(log.documents.len(), 1);
    let document = &log.documents[0];
    assert_eq!((&document.identity, document.dirty), (&DocumentIdentity::Untitled(id), true));
    assert_eq!(document.contents, b"// a draft\n");
    // The live session does not close.
    let close = f.press("file.document.close", json::object([("document", text(SESSION_DOCUMENT))]));
    assert_eq!(close.status.code(), Some(c600_command::code::ARGUMENT_FORM));
}

/// ADR-D01.81 and revision 6's R-2: opening and compiling a log change no live state; a compile result names the
/// SHA-256 of the bytes it compiled, and only a log whose compile passed is bound to its saved state. What an opening adds to
/// the solve is the file's place in the box, one record (ADR-D01.79).
#[test]
fn opening_and_compiling_a_log_change_no_live_state_and_bind_only_a_passed_log() {
    let files = MemFiles::new();
    let mut a = fixture(&files, "{}");
    a.commit(&[1, 2]);
    let exported = a.job(
        LOG_EXPORT_ROW,
        json::object([
            ("destination", text(LOG_FILE)),
            ("format", text(LogFormat::Log.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
    );
    assert_eq!(exported.get("file"), Some(&text(LOG_FILE)));
    let good = files.get(LOG_FILE).unwrap();
    let mut log = c600_log::read(&good).unwrap();
    log.saved.state = common::kernel().solved().digest().to_owned();
    files.put("logs/bad.c600log", &c600_log::write(&log).unwrap());

    let mut b = fixture(&files, "{}");
    b.commit(&[5]);
    let mut before = b.live();
    for (file, bound) in [(LOG_FILE, true), ("logs/bad.c600log", false)] {
        let opened = b.press(DOCUMENT_OPEN_ROW, json::object([("file", text(file))]));
        assert_eq!(b.answer(&opened).get("document"), Some(&text(file)));
        let compiled = b.job(DOCUMENT_COMPILE_ROW, json::object([("document", text(file))]));
        let sha = c600_digest::sha256_hex(&files.get(file).unwrap());
        assert_eq!(compiled.get("sha256"), Some(&text(&sha)), "{file}");
        assert_eq!(compiled.get("bound"), Some(&Value::Bool(bound)), "{file}");
        let state = if bound { text(&a.digest()) } else { Value::Null };
        assert_eq!(compiled.get("state"), Some(&state), "{file}");
        (before.1.workspace, before.2) = (before.1.workspace + 1, before.2 + 1);
        assert_eq!(b.live(), before, "{file}");
    }
}

/// ADR-D01.82 on the journal: a log exported from one session is checked and imported into another. The import needs
/// a passed check of the file's current bytes; it writes the recovery checkpoint of the session before it, which
/// compiles to that state; it lands on the log's saved state as one commit; it keeps the current preferences, which
/// the next save records; and `session.undo` returns to the state before it. The session's log after the import
/// still compiles to its state.
#[test]
fn a_log_import_keeps_the_preferences_writes_its_checkpoint_and_undoes() {
    let files = MemFiles::new();
    let mut a = fixture(&files, r#"{"theme":"theirs"}"#);
    a.commit(&[1, 2]);
    a.commit(&[3]);
    let exported = a.docs.export(LogFormat::Log, LOG_FILE).unwrap();
    assert_eq!(exported.get("file"), Some(&text(LOG_FILE)));

    let mut b = fixture(&files, r#"{"theme":"mine"}"#);
    b.commit(&[5]);
    let before = b.live();
    let checked = |sha: &str| json::object([("file", text(LOG_FILE)), ("sha256", text(sha))]);
    let import = |sha: &str| json::object([("checked", checked(sha)), ("confirm", Value::Bool(true))]);

    // No check of the file: nothing is written.
    let sha = c600_digest::sha256_hex(&files.get(LOG_FILE).unwrap());
    assert_eq!(b.press(LOG_IMPORT_ROW, import(&sha)).status.code(), Some(c600_command::code::RESULT_GONE));
    // A check of bytes that then change: the import is refused with the digest mismatch.
    let check = b.job(LOG_CHECK_ROW, json::object([("file", text(LOG_FILE))]));
    assert_eq!(check.get("passed"), Some(&Value::Bool(true)));
    assert_eq!(check.get("sha256"), Some(&text(&sha)));
    let good = files.get(LOG_FILE).unwrap();
    files.put(LOG_FILE, b"not a log");
    assert_eq!(b.press(LOG_IMPORT_ROW, import(&sha)).status.code(), Some(DIGEST_MISMATCH));
    // A check that did not pass: refused with its first problem's code.
    let failed = b.job(LOG_CHECK_ROW, json::object([("file", text(LOG_FILE))]));
    assert_eq!(failed.get("passed"), Some(&Value::Bool(false)));
    let bad_sha = c600_digest::sha256_hex(b"not a log");
    let refused = b.press(LOG_IMPORT_ROW, import(&bad_sha));
    assert!(refused.status.code().is_some_and(|code| code.starts_with("PS")), "{:?}", refused.status);
    assert_eq!(b.live(), before, "no refusal writes the journal");
    let checkpoint = format!("{}.checkpoint-1.c600log", SESSION_FILE.trim_end_matches(".c600log"));
    assert!(files.get(&checkpoint).is_none(), "no checkpoint before a refusal");

    files.put(LOG_FILE, &good);
    let receipt = b.press(LOG_IMPORT_ROW, import(&sha));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    assert_eq!(b.digest(), a.digest(), "the import lands on the log's saved state");
    assert_eq!(b.layer.import_checkpoint(), Some(checkpoint.as_str()));
    let saved = files.get(&checkpoint).expect("the recovery checkpoint");
    assert_eq!(compiled_state(&saved), Some(before.0.clone()), "the checkpoint holds the session before the import");
    let history = b.layer.store().clone_history();
    let last = history.transactions.last().unwrap();
    assert_eq!((last.kind, last.row.as_str()), (TransactionKind::Commit, LOG_IMPORT_ROW));
    assert_eq!(b.docs.with(|s| s.preferences().map(str::to_owned)), Some(r#"{"theme":"mine"}"#.to_owned()));
    let session = b.docs.session().unwrap();
    assert_eq!(session.preferences.as_deref(), Some(r#"{"theme":"mine"}"#), "the current preferences are kept");
    assert_eq!(compiled_state(&c600_log::write(&session).unwrap()), Some(b.digest()));

    b.step(Direction::Undo);
    assert_eq!(b.digest(), before.0, "session.undo returns to the state before the import");

    // A service started again over the same files overwrites no earlier checkpoint.
    let reader = b.layer.store().history_reader();
    let mut again = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(files.clone()), SESSION_FILE);
    assert_eq!(again.checkpoint().unwrap(), checkpoint.replace(".checkpoint-1.", ".checkpoint-2."));
    assert_eq!(files.get(&checkpoint), Some(saved), "the first checkpoint is kept");
}

/// A node that leaves the session's undo and redo stacks alone (a workspace completion of undo class `none`, which the
/// layer journals without touching either stack) can stand between an undo and the redo that repeats it. The log's
/// redo would not go forward from that node, so the conversion writes the cursor move as a `select`, and the log still
/// compiles to the session's state.
#[test]
fn a_redo_past_a_node_off_the_undo_stacks_converts_as_a_select() {
    let files = MemFiles::new();
    let mut f = fixture(&files, "{}");
    f.commit(&[1]);
    f.step(Direction::Undo);
    f.step(Direction::Redo);
    let mut history = f.layer.store().clone_history();
    assert_eq!(history.transactions.len(), 3);
    let mut completion = history.transactions[1].clone();
    completion.kind = TransactionKind::Workspace;
    completion.order = 1000;
    completion.target = None;
    completion.row = "tool.fixture.inspect".into();
    completion.job = Some(1);
    completion.result = Some("r".into());
    history.transactions.insert(2, completion);
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    let cursors: Vec<CursorAction> = log
        .moves
        .iter()
        .filter_map(|entry| match &entry.action {
            MoveAction::Cursor(cursor) => Some(cursor.action),
            _ => None,
        })
        .collect();
    assert_eq!(cursors, [CursorAction::Undo, CursorAction::Select]);
    assert_eq!(compiled_state(&c600_log::write(&log).unwrap()), Some(f.digest()));
}

/// A layout that a script gave has shares such as 0.6, and another record a size such as 1.25: the session's log is written with
/// them, in either history and in what the desk comes to, and reads back with the same numbers.
#[test]
fn a_record_with_a_number_that_is_no_integer_goes_into_the_log() {
    let files = MemFiles::new();
    let mut f = fixture(&files, "{}");
    f.commit(&[1]);
    let mut history = f.layer.store().clone_history();
    let payload = r#"{"ratio":0.6,"sizes":[1.25,-0.0,3],"far":9007199254740993,"wide":123456789012345678901234567890}"#;
    let mut kept = history.transactions[0].clone();
    kept.kind = TransactionKind::Workspace;
    kept.target = None;
    let under = |name: &str, [outer, inner]: [&'static str; 2]| {
        let payload = json::object([(outer, json::object([(inner, json::parse(payload.as_bytes()).unwrap())]))]);
        vec![RecordWrite { name: name.into(), value: Some(RecordValue { payload, provenance: "block".into() }) }]
    };
    let (theme, rules) = (["after", "theme"], ["definition", "rules"]);
    for (order, row, records, stands) in [
        (1000, "theme.select", under("overlay/change", theme), None),
        (1001, "filter.save", under("filter/saved/a", rules), None),
        (1002, "filter.save", under("filter/saved/b", rules), Some(Stands::Desk)),
    ] {
        history.transactions.push(Transaction { order, row: row.into(), records, history: stands, ..kept.clone() });
    }
    let log = session_log(&common::kernel(), &Table::h08(), &history).unwrap();
    assert_eq!(log.layout_history.len(), 1, "the layout's step stands in its own history");
    let bytes = c600_log::write(&log).unwrap();
    let read = c600_log::read(&bytes).unwrap();
    let LayoutAction::Step(step) = &read.layout_history[0].action else { panic!("no step") };
    let [.., MoveAction::Workspace(node), MoveAction::Workspace(desk)] =
        &read.moves.iter().map(|entry| entry.action.clone()).collect::<Vec<_>>()[..]
    else {
        panic!("no record")
    };
    assert_eq!((node.value.get("row"), desk.value.get("row")), (Some(&text("filter.save")), Some(&Value::Null)));
    for (value, [outer, inner]) in [(&step.value, theme), (&node.value, rules), (&desk.value, rules)] {
        let payload =
            value.get("records").unwrap().as_array().unwrap()[0].get("value").unwrap().get("payload").unwrap();
        let payload = payload.get(outer).unwrap().get(inner).unwrap();
        assert_eq!(
            payload.canonical(),
            r#"{"far":{"int":"9007199254740993"},"ratio":{"f64":"3fe3333333333333"},"sizes":[{"f64":"3ff4000000000000"},{"f64":"0000000000000000"},3],"wide":{"int":"123456789012345678901234567890"}}"#
        );
    }
    assert_eq!(compiled_state(&bytes), Some(f.digest()));
}

/// A file system on which one file is there and does not read, as one that another program holds or that the user may
/// not read.
struct Unreadable {
    files: MemFiles,
    held: String,
}

impl Files for Unreadable {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        if file == self.held {
            return Err(Error::new(
                c600_command::code::ARGUMENT_FORM,
                format!("`{file}` does not read: access denied"),
            ));
        }
        self.files.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.files.write_at(place, bytes, published)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        let file = place.name();
        if file == self.held {
            return Err(Error::new(
                c600_command::code::ARGUMENT_FORM,
                format!("`{file}` does not read: access denied"),
            ));
        }
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }
}

/// K2 P3, checkpoint names: only a name that nothing has is free. A checkpoint that is there and does not read is
/// never overwritten: the next checkpoint is refused, and the import it stands before commits nothing.
#[test]
fn a_checkpoint_that_does_not_read_is_never_overwritten() {
    let files = MemFiles::new();
    let held = SESSION_FILE.replace(LOG_SUFFIX, ".checkpoint-1.c600log");
    files.put(&held, b"an earlier checkpoint");
    let f = fixture(&files, "{}");
    let reader = f.layer.store().history_reader();
    let store = Unreadable { files: files.clone(), held: held.clone() };
    let mut service = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(store), SESSION_FILE);
    let answer = service.checkpoint();
    assert_eq!(files.get(&held).as_deref(), Some(b"an earlier checkpoint".as_slice()), "{answer:?}");
    assert!(answer.is_err(), "an access error does not say that the name is free: {answer:?}");
    assert!(service.checkpoint().is_err(), "nor does a second try step over it");
}

/// An empty folder of this test's own, under the build's temporary folder.
fn empty(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-p3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a test folder");
    folder
}

fn refusal<T: std::fmt::Debug>(answer: Result<T, Error>) -> &'static str {
    answer.expect_err("a refusal").code
}

/// K2 P3, checkpoint names on a file system: a free name takes the whole file, a file that is there keeps its bytes, and
/// a name whose file does not read (a folder stands there) refuses.
#[test]
fn a_file_is_created_only_under_a_name_that_nothing_has() {
    let root = empty("create");
    let files = FsFiles::new(&root).unwrap();
    assert!(files.create_fixture("saves/a.c600log", b"one").unwrap());
    assert!(!files.create_fixture("saves/a.c600log", b"two").unwrap());
    assert_eq!(files.read("saves/a.c600log").unwrap(), b"one");
    std::fs::create_dir(root.join("saves/b.c600log")).unwrap();
    assert!(files.create_fixture("saves/b.c600log", b"three").is_err());
    assert!(root.join("saves/b.c600log").is_dir());
    drop(files);
    std::fs::remove_dir_all(root).unwrap();
}

/// A folder that the solver opens is judged by where it is: beside a person's own folder called "Journal" and behind a
/// link that leads to a person's folder it opens, behind one that leads to a session it does not.
#[test]
fn a_persons_own_folder_opens_wherever_it_lies() {
    let root = empty("own-folders");
    let [session, diary] = ["one", "diary"].map(|name| root.join(name));
    std::fs::create_dir(&session).unwrap();
    std::fs::write(session.join("journal"), b"j").unwrap();
    for own in ["journal", "scripts"] {
        std::fs::create_dir_all(diary.join(own)).unwrap();
    }
    let folders = Folders::new(&session).unwrap();
    assert_eq!(folders.grant(&diary.join("scripts")).unwrap(), "scripts");
    let (own, held) = (root.join("own-link"), root.join("held-link"));
    common::link_folder(&own, &diary);
    common::link_folder(&held, &session);
    assert_eq!(folders.grant(&own).unwrap(), "diary");
    assert_eq!(refusal(folders.grant(&held)), c600_command::code::ARGUMENT_FORM);
    drop(folders);
    for link in [own, held] {
        std::fs::remove_dir(&link).or_else(|_| std::fs::remove_file(&link)).unwrap();
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// K2 P3, granted folders: a document lies in a folder the solver opened, under one name; no name leaves the folder; and
/// neither this session's folder nor another's is reached, by a folder or through one.
#[test]
fn documents_are_reached_only_in_open_folders_and_never_in_a_session() {
    let root = empty("folders");
    let [session, other, logs, more] = ["s/one", "s/two", "logs", "x/logs"].map(|name| root.join(name));
    for folder in [&session, &other, &logs, &more] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for held in [&session, &other] {
        std::fs::write(held.join("journal"), b"j").unwrap();
        std::fs::write(held.join("lock"), b"").unwrap();
    }
    std::fs::create_dir(session.join("saves")).unwrap();
    let outside = root.join("out.6cs");
    std::fs::write(&outside, b"outside").unwrap();
    let folders = Folders::new(&session).unwrap();
    let files = folders.clone();
    assert_eq!(refusal(files.read("logs/a.6cs")), c600_command::code::NOT_GRANTED, "no folder is open yet");
    // The session's folder, a folder over it, a folder in it and another session's folder.
    for held in [&session, &root.join("s"), &root, &session.join("saves"), &other] {
        assert_eq!(refusal(folders.grant(held)), c600_command::code::ARGUMENT_FORM, "{held:?}");
    }
    assert!(folders.grant(&root.join("missing")).is_err());
    assert!(folders.names().is_empty());

    assert_eq!(folders.grant(&logs).unwrap(), "logs");
    assert_eq!(folders.grant(&logs).unwrap(), "logs", "an open folder keeps its name");
    assert_eq!(folders.grant(&more).unwrap(), "logs-2");
    assert_eq!(folders.names(), ["logs", "logs-2"]);
    files.replace_fixture("logs/deep/a.6cs", b"one").unwrap();
    assert_eq!(files.read("logs/deep/a.6cs").unwrap(), b"one");
    assert_eq!(std::fs::read(logs.join("deep/a.6cs")).unwrap(), b"one");
    assert!(!logs.join("deep/a.6cs.partial").exists());
    let up = "..";
    let names = [
        format!("logs/{up}/out.6cs"),
        format!("logs/deep/{up}/{up}/out.6cs"),
        "logs".to_owned(),
        "logs/".to_owned(),
        "out.6cs".to_owned(),
        "logs\\deep/a.6cs".to_owned(),
        String::new(),
        outside.to_str().expect("a UTF-8 path").to_owned(),
    ];
    for name in &names {
        assert!(files.read(name).is_err(), "{name}");
        assert!(files.replace_fixture(name, b"two").is_err(), "{name}");
        assert!(files.create_fixture(name, b"two").is_err(), "{name}");
    }
    assert_eq!(std::fs::read(&outside).unwrap(), b"outside");
    // A file system that takes either case still gives a file one name.
    assert!(files.read("logs/deep/A.6cs").is_err());
    // A session that comes to lie in an open folder is still no document.
    std::fs::create_dir(logs.join("s3")).unwrap();
    std::fs::write(logs.join("s3/journal"), b"j").unwrap();
    std::fs::write(logs.join("s3/lock"), b"").unwrap();
    assert_eq!(refusal(files.read("logs/s3/journal")), c600_command::code::NOT_GRANTED);
    assert_eq!(refusal(files.replace_fixture("logs/s3/a.6cs", b"x")), c600_command::code::NOT_GRANTED);
    // So is a folder that is being made, or that a stopped making left behind (K2 P8).
    let unfinished = logs.join(".two.7-1.new");
    std::fs::create_dir_all(&unfinished).unwrap();
    std::fs::write(unfinished.join("a.6cs"), b"half").unwrap();
    assert_eq!(refusal(files.read("logs/.two.7-1.new/a.6cs")), c600_command::code::ARGUMENT_FORM);
    assert_eq!(refusal(files.replace_fixture("logs/.two.7-1.new/a.6cs", b"x")), c600_command::code::ARGUMENT_FORM);
    assert_eq!(refusal(folders.grant(&unfinished)), c600_command::code::ARGUMENT_FORM);
    assert_eq!(std::fs::read(unfinished.join("a.6cs")).unwrap(), b"half");
    drop((folders, files));
    std::fs::remove_dir_all(root).unwrap();
}

/// K2 P3: the live session's log and its checkpoints stay in the session's own files, also after the session was saved
/// as a document.
#[test]
fn the_sessions_log_and_checkpoints_lie_apart_from_the_documents() {
    let (files, own) = (MemFiles::new(), MemFiles::new());
    let mut f = installed(&files, "{}", Some(&own));
    f.commit(&[1]);
    f.press(EXIT_ROW, json::object([]));
    assert!(own.get(SESSION_FILE).is_some() && files.get(SESSION_FILE).is_none());
    let args = json::object([("document", text(SESSION_DOCUMENT)), ("destination", text("logs/mine.c600log"))]);
    let saved = f.press("file.document.save_as", args);
    assert_eq!(f.answer(&saved).get("file"), Some(&text("logs/mine.c600log")));
    assert_eq!(f.docs.with(|s| s.session_file().to_owned()), "logs/mine.c600log");
    let checkpoint = f.docs.checkpoint().unwrap();
    assert_eq!(checkpoint, SESSION_FILE.replace(LOG_SUFFIX, ".checkpoint-1.c600log"));
    assert!(own.get(&checkpoint).is_some() && files.get(&checkpoint).is_none());
}

/// K2 P3: the layer's job thread and the editor share one store. A cancelled long answer writes no file and keeps no
/// check, so the last valid ones stand.
#[test]
fn a_cancelled_long_answer_writes_no_file_and_keeps_no_check() {
    let files = MemFiles::new();
    let mut f = fixture(&files, "{}");
    f.commit(&[1, 2]);
    let reader = f.layer.store().history_reader();
    let store = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(files.clone()), SESSION_FILE);
    let mut shared = SharedDocuments::new(store);
    let end = Arc::new(JobEnd::default());
    let mut worker = shared.worker(end.clone());
    worker.export(LogFormat::Log, LOG_FILE).unwrap();
    let good = files.get(LOG_FILE).unwrap();
    let checked = CheckedFile { file: LOG_FILE.into(), sha256: c600_digest::sha256_hex(&good) };
    assert!(!end.decide(), "an answer that writes decides, so a later stop comes too late");

    f.commit(&[3]);
    assert_eq!(refusal(worker.export(LogFormat::Log, LOG_FILE)), c600_command::code::BY_USER);
    assert_eq!(files.get(LOG_FILE), Some(good), "the last valid export stands");
    assert_eq!(refusal(worker.check(LOG_FILE)), c600_command::code::BY_USER);
    assert_eq!(shared.import_plan(&checked).err().map(|e| e.code), Some(c600_command::code::RESULT_GONE));
    let mut worker = shared.worker(Arc::default());
    worker.check(LOG_FILE).unwrap();
    assert!(shared.import_plan(&checked).is_ok(), "the check is the shared store's");

    let created = shared.create(DocumentKind::Script).unwrap();
    let id = created.get("document").and_then(Value::as_str).unwrap().to_owned();
    shared.with(|s| s.edit(&id, "// é\n".as_bytes())).unwrap();
    let seen = shared.with(|s| s.document(&id)).unwrap();
    assert_eq!((seen.get("contents"), seen.get("dirty")), (Some(&text("// é\n")), Some(&Value::Bool(true))));
    assert_eq!(seen.get("file"), Some(&Value::Null));
    let compiled = worker.compile(&id).unwrap();
    assert_eq!(compiled.get("sha256"), seen.get("sha256"), "the thread's handle reaches the same documents");
    // The thread's handle keeps no document and no journal once the session is gone.
    drop(shared);
    assert_eq!(refusal(worker.compile(&id)), c600_command::code::BY_USER);
}
/// Every entry under `folder`, empty folders included, with each file's bytes.
fn entries(folder: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            found.push((path.clone(), None));
            found.extend(entries(&path));
        } else {
            let bytes = std::fs::read(&path).expect("a file");
            found.push((path, Some(bytes)));
        }
    }
    found.sort();
    found
}

/// Makes `link` lead to the folder `target`: a junction on Windows, which needs no right, and a symbolic link elsewhere.
fn lead(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a link");
    #[cfg(not(unix))]
    {
        // `mklink` reads a `/` in a path as a switch.
        let plain = [link, target].map(|path| path.components().collect::<PathBuf>());
        let made = std::process::Command::new("cmd").args(["/D", "/C", "mklink", "/J"]).args(plain).output();
        assert!(made.expect("cmd runs").status.success(), "a junction");
    }
    assert!(link.join("mark").is_file(), "the link leads to its target");
}

/// K2 P3, P3-03: a folder that the solver opened is that folder and no other. Windows keeps it in its place while it is
/// open (`c600_platform::hold_directory`). Elsewhere another folder that comes to have its name, a plain one or one behind
/// a link, there or on the way to it, is refused, and nothing in it changes.
#[test]
fn a_folder_that_was_replaced_is_refused_and_never_followed() {
    for linked in [false, true] {
        for above in [false, true] {
            let root = empty(&format!("replaced-{linked}-{above}"));
            let session = root.join("session");
            let (granted, other) = (root.join("home/logs"), root.join("elsewhere/logs"));
            for folder in [&session, &granted, &other] {
                std::fs::create_dir_all(folder).unwrap();
            }
            std::fs::write(granted.join("a.6cs"), b"mine").unwrap();
            std::fs::write(other.join("a.6cs"), b"another's").unwrap();
            std::fs::write(other.join("mark"), b"").unwrap();
            std::fs::write(root.join("elsewhere/mark"), b"").unwrap();
            let folders = Folders::new(&session).unwrap();
            folders.grant(&granted).unwrap();
            let files = folders.clone();
            assert_eq!(files.read("logs/a.6cs").unwrap(), b"mine");

            let (from, to) = if above { ("home", "elsewhere") } else { ("home/logs", "elsewhere/logs") };
            let case = format!("linked {linked}, above {above}");
            let moved = std::fs::rename(root.join(from), root.join("moved"));
            assert_eq!(moved.is_ok(), cfg!(unix), "{case}: {moved:?}");
            if moved.is_err() {
                files.replace_fixture("logs/a.6cs", b"mine still").unwrap();
                assert_eq!(files.read("logs/a.6cs").unwrap(), b"mine still", "{case}");
                drop((folders, files));
                std::fs::rename(root.join(from), root.join("moved")).expect("a closed folder moves");
                std::fs::remove_dir_all(&root).unwrap();
                continue;
            }
            if linked {
                lead(&root.join(from), &root.join(to));
            } else {
                std::fs::rename(root.join(to), root.join(from)).unwrap();
            }
            let there = if linked { root.join("elsewhere") } else { root.join("home") };
            let before = entries(&there);
            assert!(files.read("logs/a.6cs").is_err(), "{case}: read");
            assert!(files.replace_fixture("logs/a.6cs", b"written").is_err(), "{case}: write");
            assert!(files.create_fixture("logs/b.6cs", b"written").is_err(), "{case}: create");
            assert_eq!(entries(&there), before, "{case}");
            std::fs::remove_dir_all(&root).unwrap();
        }
    }
}

/// K2 P3, P3-03 and P3-15: the session's own files lie in a plain folder in the session, which the first write makes. A
/// link or a file in its place is refused, and so is another folder that takes its place later.
#[test]
fn a_sessions_files_lie_in_a_plain_folder_in_it() {
    let root = empty("inside");
    let (session, other) = (root.join("session"), root.join("elsewhere"));
    std::fs::create_dir(&session).unwrap();
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("mark"), b"").unwrap();
    let saves = session.join("saves");
    let gone = || std::fs::remove_dir(&saves).or_else(|_| std::fs::remove_file(&saves)).unwrap();
    let refused = |files: &FsFiles, case: &str| {
        assert!(files.replace_fixture("a.c600log", b"two").is_err(), "{case}");
        assert!(files.create_fixture("b.c600log", b"two").is_err(), "{case}");
        assert_eq!(entries(&other), [(other.join("mark"), Some(Vec::new()))], "{case}");
    };
    let files = FsFiles::inside(&session, "saves").unwrap();
    assert!(files.read("a.c600log").is_err());
    assert_eq!(entries(&session), [], "nothing is made before the first write");
    lead(&saves, &other);
    refused(&files, "a link before the first write");
    assert!(FsFiles::inside(&session, "saves").is_err(), "a link is no folder of the session");
    gone();
    std::fs::write(&saves, b"a file").unwrap();
    refused(&files, "a file before the first write");
    assert!(FsFiles::inside(&session, "saves").is_err());
    gone();

    files.replace_fixture("a.c600log", b"one").unwrap();
    assert_eq!(files.read("a.c600log").unwrap(), b"one");
    let moved = std::fs::rename(&saves, root.join("moved"));
    assert_eq!(moved.is_ok(), cfg!(unix), "Windows keeps the open folder in its place: {moved:?}");
    if moved.is_ok() {
        std::fs::create_dir(&saves).unwrap();
        refused(&files, "another folder");
        gone();
        lead(&saves, &other);
        refused(&files, "a link");
    } else {
        files.replace_fixture("a.c600log", b"two").unwrap();
    }
    drop(files);
    std::fs::remove_dir_all(root).unwrap();
}

/// K2 P3, P3-04: a save makes its own new file first and takes no other: a file whose name another program's save or an
/// earlier one left beside the target keeps its bytes, when the save succeeds and when it fails, and a save leaves nothing
/// of its own behind.
#[test]
fn a_save_touches_no_file_but_its_target() {
    let root = empty("sibling");
    std::fs::write(root.join("a.6cs.partial"), b"another file").unwrap();
    std::fs::write(root.join("b.6cs.partial"), b"another file").unwrap();
    // A folder stands where the second save goes, so its last step fails.
    std::fs::create_dir(root.join("b.6cs")).unwrap();
    let files = FsFiles::new(&root).unwrap();
    files.replace_fixture("a.6cs", b"one").unwrap();
    assert!(files.replace_fixture("b.6cs", b"two").is_err());
    let expected = [
        ("a.6cs", Some(b"one".to_vec())),
        ("a.6cs.partial", Some(b"another file".to_vec())),
        ("b.6cs", None),
        ("b.6cs.partial", Some(b"another file".to_vec())),
    ];
    assert_eq!(entries(&root), expected.map(|(name, bytes)| (root.join(name), bytes)));
    drop(files);
    std::fs::remove_dir_all(root).unwrap();
}

/// K2 P3, P3-11: a folder that holds a journal is a session, with or without a lock: a practice fixture that is only read
/// and a recovery copy have none.
#[test]
fn a_session_without_a_lock_holds_no_documents_either() {
    let root = empty("lockless");
    let (session, fixture) = (root.join("session"), root.join("cases/fixture"));
    for folder in [&session, &fixture.join("deep")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(fixture.join("journal"), b"j").unwrap();
    let folders = Folders::new(&session).unwrap();
    for held in [&fixture, &fixture.join("deep")] {
        assert_eq!(folders.grant(held).map_err(|e| e.code), Err(c600_command::code::ARGUMENT_FORM), "{held:?}");
    }
    assert_eq!(folders.grant(&root.join("cases")).unwrap(), "cases");
    let files = folders.clone();
    let before = entries(&root);
    for name in ["cases/fixture/journal", "cases/fixture/a.c600log", "cases/fixture/deep/a.c600log"] {
        assert_eq!(refusal(files.read(name)), c600_command::code::NOT_GRANTED, "{name}");
        assert_eq!(refusal(files.replace_fixture(name, b"x")), c600_command::code::NOT_GRANTED, "{name}");
        assert_eq!(refusal(files.create_fixture(name, b"x")), c600_command::code::NOT_GRANTED, "{name}");
    }
    assert_eq!(entries(&root), before);
    drop((folders, files));
    std::fs::remove_dir_all(root).unwrap();
}

/// K2 P3, P3-16: whenever a checkpoint's name can be seen, the whole checkpoint is there, so a program that ends at any
/// moment of the write leaves a whole one or none.
#[test]
fn a_checkpoint_appears_whole_or_not_at_all() {
    let root = empty("whole");
    let bytes = vec![7; 1 << 20];
    let name = |n: u32| format!("s.checkpoint-{n}.c600log");
    let files = FsFiles::new(&root).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let end = Instant::now() + Duration::from_secs(120);
            for n in 0..100 {
                let seen = loop {
                    match std::fs::read(root.join(name(n))) {
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => assert!(Instant::now() < end, "{n}"),
                        seen => break seen.expect("a file that reads"),
                    }
                };
                assert!(seen == bytes, "checkpoint {n} was seen with {} of its {} bytes", seen.len(), bytes.len());
            }
        });
        for n in 0..100 {
            assert!(files.create_fixture(&name(n), &bytes).unwrap());
            assert!(!files.create_fixture(&name(n), b"another").unwrap());
        }
    });
    assert_eq!(entries(&root).len(), 100, "no write leaves a file of its own");
    drop(files);
    std::fs::remove_dir_all(root).unwrap();
}
/// A document's id in an answer.
fn id(answer: &Value) -> String {
    answer.get("document").and_then(Value::as_str).expect("a document").to_owned()
}

/// K2 P3, P3-12: a file has one document, whatever name leads to it and however the document came to have the file, so no
/// save can change a file under another document that thinks it has it.
#[test]
fn a_file_has_one_document_however_it_is_reached() {
    let root = empty("one-document");
    let (session, logs) = (root.join("session"), root.join("logs"));
    std::fs::create_dir(&session).unwrap();
    std::fs::create_dir_all(logs.join("deep")).unwrap();
    std::fs::write(logs.join("deep/a.6cs"), b"one").unwrap();
    let folders = Folders::new(&session).unwrap();
    assert_eq!(folders.grant(&logs).unwrap(), "logs");
    assert_eq!(folders.grant(&logs.join("deep")).unwrap(), "deep");
    let mut f = fixture(&MemFiles::new(), "{}");
    f.commit(&[1]);
    let reader = f.layer.store().history_reader();
    let mut store = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(folders), SESSION_FILE);
    store.set_session_files(Box::new(MemFiles::new()));

    // Two open folders lead to it.
    let a = id(&store.open("logs/deep/a.6cs").unwrap());
    store.edit(&a, b"two").unwrap();
    let again = store.open("deep/a.6cs").unwrap();
    assert_eq!((id(&again), again.get("dirty")), (a.clone(), Some(&Value::Bool(true))));
    assert_eq!(store.open_documents().len(), 1);
    // An untitled document that was saved has its file, and the file its document.
    let b = id(&store.create(DocumentKind::Script).unwrap());
    store.edit(&b, b"bee").unwrap();
    store.save_as(&b, "logs/b.6cs").unwrap();
    assert_eq!(id(&store.open("logs/b.6cs").unwrap()), b);
    assert_eq!(store.open_documents().len(), 2);
    // No document takes another's file.
    assert_eq!(refusal(store.save_as(&b, "deep/a.6cs")), c600_command::code::ARGUMENT_FORM);
    assert_eq!(std::fs::read(logs.join("deep/a.6cs")).unwrap(), b"one");
    assert_eq!(store.document(&b).unwrap().get("file"), Some(&text("logs/b.6cs")));
    // The live session's log is the live session's file: opened, it gives the live session.
    store.save_as(SESSION_DOCUMENT, "logs/live.c600log").unwrap();
    let live = store.open("logs/live.c600log").unwrap();
    assert_eq!((id(&live).as_str(), live.get("dirty")), (SESSION_DOCUMENT, Some(&Value::Bool(false))));
    let log = id(&store.create(DocumentKind::Log).unwrap());
    let saved = std::fs::read(logs.join("live.c600log")).unwrap();
    assert_eq!(refusal(store.save_as(&log, "logs/live.c600log")), c600_command::code::ARGUMENT_FORM);
    store.save_as(&log, "logs/log.c600log").unwrap();
    assert_eq!(refusal(store.save_as(SESSION_DOCUMENT, "logs/log.c600log")), c600_command::code::ARGUMENT_FORM);
    // Neither does an export.
    for file in ["logs/live.c600log", "logs/log.c600log"] {
        assert_eq!(refusal(store.export(LogFormat::Log, file)), c600_command::code::ARGUMENT_FORM, "{file}");
    }
    assert_eq!(std::fs::read(logs.join("live.c600log")).unwrap(), saved);
    // A document that moved to another file leaves its first one to a document of its own.
    store.save_as(&a, "logs/c.6cs").unwrap();
    let first = id(&store.open("deep/a.6cs").unwrap());
    assert_ne!(first, a);
    assert_eq!(store.document(&first).unwrap().get("contents"), Some(&text("one")));
    assert_eq!(store.document(&a).unwrap().get("contents"), Some(&text("two")));
    // Its first name too, once its document is closed and another has it.
    store.close(&first, false).unwrap();
    let first = id(&store.open("logs/deep/a.6cs").unwrap());
    assert_ne!(first, a);
    assert_eq!(store.document(&a).unwrap().get("contents"), Some(&text("two")));
    drop(store);
    std::fs::remove_dir_all(root).unwrap();
}

/// Files whose next read and next write of [`LOG_FILE`] wait twice at a barrier: once there, and once to go on.
#[derive(Clone)]
struct Slow {
    files: MemFiles,
    armed: Arc<AtomicBool>,
    gate: Arc<Barrier>,
}

impl Slow {
    fn wait(&self, file: &str) {
        if file == LOG_FILE && self.armed.swap(false, Ordering::SeqCst) {
            self.gate.wait();
            self.gate.wait();
        }
    }
}

impl Files for Slow {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.wait(file);
        self.files.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.wait(place.name());
        self.files.write_at(place, bytes, published)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }
}

/// K2 P3, P3-07: while a file is read or written the documents are free: the editor reads and changes them, whether a job
/// or a save works on the file. The outcome is recorded when the work ends, for the bytes it had.
#[test]
fn the_documents_are_free_while_a_file_is_read_or_written() {
    let mut f = fixture(&MemFiles::new(), "{}");
    f.commit(&[1]);
    let slow = Slow { files: MemFiles::new(), armed: Arc::default(), gate: Arc::new(Barrier::new(2)) };
    let reader = f.layer.store().history_reader();
    let store = DocumentStore::new(common::kernel(), Table::h08(), reader, Box::new(slow.clone()), SESSION_FILE);
    let mut shared = SharedDocuments::new(store);
    shared.export(LogFormat::Log, LOG_FILE).unwrap();
    let draft = id(&shared.create(DocumentKind::Script).unwrap());
    for what in ["check", "export", "open", "save"] {
        let before = slow.files.get(LOG_FILE).unwrap();
        let mut busy = shared.clone();
        let worker = shared.worker(Arc::default());
        slow.armed.store(true, Ordering::SeqCst);
        let work = std::thread::spawn(move || {
            let mut worker = worker;
            match what {
                "check" => worker.check(LOG_FILE),
                "export" => worker.export(LogFormat::Log, LOG_FILE),
                "open" => busy.open(LOG_FILE),
                _ => busy.save(LOG_FILE),
            }
        });
        slow.gate.wait();
        let (done, seen) = mpsc::channel();
        let (mut editor, draft) = (shared.clone(), draft.clone());
        let edit = std::thread::spawn(move || {
            editor.with(|s| s.edit(&draft, what.as_bytes())).unwrap();
            if what == "save" {
                editor.with(|s| s.edit(LOG_FILE, b"changed while it was saved")).unwrap();
            }
            let seen = editor.with(|s| s.document(&draft)).unwrap();
            let spare = id(&editor.create(DocumentKind::Script).unwrap());
            editor.close(&spare, true).unwrap();
            let _ = done.send(seen);
        });
        let seen = seen.recv_timeout(Duration::from_secs(5));
        slow.gate.wait();
        work.join().unwrap().unwrap_or_else(|e| panic!("{what}: {e:?}"));
        edit.join().unwrap();
        let seen = seen.unwrap_or_else(|_| panic!("the editor waited for the file of `{what}`"));
        assert_eq!(seen.get("contents"), Some(&text(what)));
        if what == "check" {
            let checked = CheckedFile { file: LOG_FILE.into(), sha256: c600_digest::sha256_hex(&before) };
            assert!(shared.import_plan(&checked).is_ok(), "the check was kept");
        }
        if what == "save" {
            assert_eq!(slow.files.get(LOG_FILE), Some(before), "the save wrote the bytes it began with");
            let saved = shared.with(|s| s.document(LOG_FILE)).unwrap();
            assert_eq!(saved.get("dirty"), Some(&Value::Bool(true)), "what changed during the save is not saved");
        }
    }
}
#[test]
fn r4_12_the_document_fixture_reserves_at_admission() {
    let mut f = fixture(&MemFiles::new(), "{}");
    let started = f.press(
        LOG_EXPORT_ROW,
        json::object([
            ("destination", text(LOG_FILE)),
            ("format", text(LogFormat::Log.name())),
            ("history", text(WHOLE_SESSION)),
        ]),
    );
    assert!(matches!(started.status, Status::Running(_)));
    let saved = f.press(
        "file.document.save_as",
        json::object([("document", text(SESSION_DOCUMENT)), ("destination", text(LOG_FILE))]),
    );
    assert!(matches!(saved.status,Status::Refused(ref e) if e.code == c600_command::code::ARGUMENT_FORM));
    f.layer.run_jobs();
    let result = f.layer.outcome(&started.command, &started.request).unwrap();
    assert_eq!(f.answer(&result).get("file"), Some(&text(LOG_FILE)));
}

/// A script whose file has Windows line ends compiles as the editor reads it, whose field has one form of line end, and
/// the result is bound to the bytes of the file. A line end that no field makes is refused as before (LG1.3).
#[test]
fn a_script_with_windows_line_ends_compiles_as_the_editor_reads_it() {
    let files = MemFiles::new();
    let script = "edition \"6cs-1\";\nmodule m requires [];\n\nexport fn f() -> Nat effects [] {\n    return 1;\n}\n";
    let mut f = fixture(&files, "{}");
    let mut compiled = |name: &str, contents: String| {
        files.put(name, contents.as_bytes());
        f.press(DOCUMENT_OPEN_ROW, json::object([("file", text(name))]));
        let compiled = f.job(DOCUMENT_COMPILE_ROW, json::object([("document", text(name))]));
        assert_eq!(compiled.get("sha256"), Some(&text(&c600_digest::sha256_hex(contents.as_bytes()))), "{name}");
        (compiled.get("passed").cloned(), compiled.get("problems").cloned())
    };
    let good = compiled("logs/unix.6cs", script.to_owned());
    assert_eq!(good, (Some(Value::Bool(true)), Some(Value::Array(Vec::new()))));
    assert_eq!(compiled("logs/windows.6cs", script.replace('\n', "\r\n")), good);
    let bad = compiled("logs/unix-bad.6cs", script.replace("return 1", "return x"));
    assert_eq!(bad.0, Some(Value::Bool(false)));
    assert_eq!(compiled("logs/windows-bad.6cs", script.replace("return 1", "return x").replace('\n', "\r\n")), bad);
    let lone = compiled("logs/lone.6cs", script.replace("return 1;\n", "return 1;\r"));
    assert_eq!(lone.0, Some(Value::Bool(false)));
}

/// Never: the compile passes a stage that the host's editor refuses. With the host's limits a stage that counts more than
/// it says is refused, in a script and in the cell of a notebook; without them it is checked as a module is, and a module is
/// compiled as before either way.
#[test]
fn a_stage_is_compiled_under_the_limits_of_the_host() {
    let stage = |ops: u64| {
        format!(
            "edition \"6cs-1\";\nstage vertex s ops {ops} overdraw 1;\n\n\
             export fn main(x: Approx<P24>, y: Approx<P24>, z: Approx<P24>, w: Approx<P24>)\n    \
             -> record {{ x: Approx<P24>, y: Approx<P24>, z: Approx<P24> }} effects [] {{\n    \
             return record {{ x = approx_add(x, w), y = approx_add(y, w), z = approx_add(z, w) }};\n}}\n"
        )
    };
    let module = "edition \"6cs-1\";\nmodule m requires [];\n\nexport fn f() -> Nat effects [] {\n    return 1;\n}\n";
    let notebook = |script: &str| {
        let script = text(script).canonical();
        format!(
            "{{\"format\":\"600-cell-notebook-1\",\"title\":\"n\",\"cells\":[\n\
             {{\"id\":\"a\",\"kind\":\"script\",\"module\":\"s\",\"text\":{script}}}\n],\"unknown\":{{}}}}\n"
        )
    };
    let limits = StageLimits {
        tier: 1,
        weights: [("approx_add".to_owned(), 1)].into(),
        max_ops: 256,
        max_overdraw: 108,
        max_loop_count: 8,
        max_loop_depth: 2,
    };
    for limited in [false, true] {
        let files = MemFiles::new();
        let mut f = arranged(&files, |service| {
            if limited {
                service.set_stage_limits(limits.clone());
            }
        });
        let mut compiled = |name: &str, contents: &str| {
            files.put(name, contents.as_bytes());
            f.press(DOCUMENT_OPEN_ROW, json::object([("file", text(name))]));
            let compiled = f.job(DOCUMENT_COMPILE_ROW, json::object([("document", text(name))]));
            let problems = compiled.get("problems").and_then(Value::as_array).unwrap();
            let code = problems.first().map(|one| one.get("code").and_then(Value::as_str).unwrap().to_owned());
            assert_eq!(compiled.get("passed"), Some(&Value::Bool(code.is_none())), "{}", compiled.canonical());
            code
        };
        assert_eq!(compiled("logs/module.6cs", module), None);
        assert_eq!(compiled("logs/enough.6cs", &stage(3)), None);
        let refused = limited.then(|| "LG2:type.stage_rule_violation".to_owned());
        assert_eq!(compiled("logs/less.6cs", &stage(2)), refused, "with the limits: {limited}");
        assert_eq!(compiled("logs/enough.6nb", &notebook(&stage(3))), None);
        assert_eq!(compiled("logs/less.6nb", &notebook(&stage(2))), refused, "a cell, with the limits: {limited}");
    }
}

/// A notebook with these scripts, one in each cell after a cell of text.
fn scripts(cells: &[&str]) -> String {
    let cell = |(at, script): (usize, &&str)| {
        let script = text(script).canonical();
        format!("{{\"id\":\"c{at}\",\"kind\":\"script\",\"module\":\"s{at}\",\"text\":{script}}}")
    };
    let cells: Vec<_> = cells.iter().enumerate().map(cell).collect();
    format!(
        "{{\"format\":\"600-cell-notebook-1\",\"title\":\"n\",\"cells\":[\n\
         {{\"id\":\"a\",\"kind\":\"text\",\"text\":\"words\"}},\n{}\n],\"unknown\":{{}}}}\n",
        cells.join(",\n")
    )
}

/// Never (P7.12): a sound script or cell that imports a module is said to have problems, one that imports nothing usable
/// passes, or a problem stands at another cell or line than its own.
#[test]
fn a_compile_reads_the_modules_that_a_script_imports() {
    let own = |source: &str| {
        let kept = Kept::own(source.as_bytes(), Ingress::Local).unwrap();
        Ok(Stand { digest: c600_digest::sha256_hex(source.as_bytes()), kept })
    };
    let module = |body: &str| {
        format!(
            "edition \"6cs-1\";\nmodule near requires [];\nimport w \"words\";\n\n\
             export fn twice(x: Word) -> Word effects [] {{\n    return {body};\n}}\n"
        )
    };
    let caller = |import: &str, call: &str| {
        format!(
            "edition \"6cs-1\";\nmodule mine requires [];\n\nimport m \"{import}\";\n\n\
             export fn f() -> Word effects [] {{\n    return {call};\n}}\n"
        )
    };
    let (shipped, mine) = ("m.power(word[1, 3], 2)", "m.twice(word[1, 3])");
    let stands = Arc::new(std::sync::Mutex::new(Arc::new(Modules::from([
        (versioned("near", 1), own(&module("w.power(x, 2)"))),
        (versioned("near", 2), own(&module("w.power(x)"))),
        (versioned("near", 3), Err("another author wrote it, and you have not agreed to it".to_owned())),
    ]))));
    let files = MemFiles::new();
    let now = stands.clone();
    let mut f = arranged(&files, |service| {
        service.set_modules(Arc::new(move || now.lock().unwrap().clone()));
    });
    // The problems of a file, each with its cell, its line and its words.
    let mut count = 0;
    let mut compiled = |ending: &str, contents: &str| {
        count += 1;
        let name = format!("logs/{count}.{ending}");
        files.put(&name, contents.as_bytes());
        f.press(DOCUMENT_OPEN_ROW, json::object([("file", text(&name))]));
        let compiled = f.job(DOCUMENT_COMPILE_ROW, json::object([("document", text(&name))]));
        let problems = compiled.get("problems").and_then(Value::as_array).unwrap();
        assert_eq!(compiled.get("passed"), Some(&Value::Bool(problems.is_empty())), "{}", compiled.canonical());
        let number = |of: &Value, name: &str| of.get(name).expect("the field").as_i64();
        let all = problems.iter().map(|one| {
            assert_eq!(one.get("cell").is_some(), ending == "6nb", "{}", one.canonical());
            let message = one.get("message").and_then(Value::as_str).unwrap().to_owned();
            (one.get("cell").and_then(Value::as_i64), number(one, "line"), message)
        });
        all.collect::<Vec<_>>()
    };

    for (import, call) in [("words", shipped), ("near@1", mine)] {
        let source = caller(import, call);
        assert_eq!(compiled("6cs", &source), [], "{import}");
        assert_eq!(compiled("6cs", &source.replace('\n', "\r\n")), [], "{import}, with the line ends of Windows");
        assert_eq!(compiled("6nb", &scripts(&[&source])), [], "{import} in a cell");
    }
    // What is wrong stands at the line of the import, or of its use, in the solver's own text.
    let gone = "there is no version 9 of your module near; the newest is \"near@2\"";
    let held = "near@3 cannot be used: another author wrote it, and you have not agreed to it";
    for (source, line, why) in [
        (caller("near@9", mine), Some(4), gone),
        (caller("near@3", mine), Some(4), held),
        (caller("words", "m.powers(word[1, 3], 2)"), Some(7), "powers"),
        // The fault of an imported text has the name and the line of that one, and no line here.
        (caller("near@2", mine), None, "near@2, line 6: "),
    ] {
        let found = compiled("6cs", &source);
        assert!(found[0].2.contains(why), "{found:?}");
        assert_eq!((found[0].0, found[0].1), (None, line), "{found:?}");
        let in_cells = compiled("6nb", &scripts(&[&caller("words", shipped), &source]));
        let cell = |(_, line, why): (Option<i64>, Option<i64>, String)| (Some(3), line, why);
        assert_eq!(in_cells, found.into_iter().map(cell).collect::<Vec<_>>());
    }
    // A version that is taken away or given while the service lives counts from the next compile on.
    *stands.lock().unwrap() = Arc::new(Modules::new());
    let found = compiled("6cs", &caller("near@1", mine));
    assert_eq!((found[0].1, found[0].2.as_str()), (Some(4), "you have saved no module near"));
    assert_eq!(compiled("6cs", &caller("words", shipped)), []);
}
