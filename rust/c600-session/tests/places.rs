//! K2 P3's rule of places: within the program no operation overwrites a file that a document, a save, an export or a
//! session's log has, and no text is lost by a close, a resume or a late thread. Each test stops a thread at the point
//! where another operation could take its file, its document or its folder, and looks at what the files hold afterwards.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use c600_command::{
    code, Caller, CommandLayer, DocumentKind, Documents, Error, LogFormat, Secret, Shell, Status, Table,
    LOG_EXPORT_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, FilePlace, Files, Folders, MemFiles, Places, SharedDocuments};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];
const SESSION_FILE: &str = "session.c600log";

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// A point that a thread passes, or stops at once when the test asks it to, until the test lets it go on.
#[derive(Clone, Default)]
struct Gate(Arc<(Mutex<At>, Condvar)>);

#[derive(Clone, Copy, Default, PartialEq)]
enum At {
    #[default]
    Open,
    Armed,
    Stopped,
}

impl Gate {
    fn at(&self) -> MutexGuard<'_, At> {
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, at: At) {
        *self.at() = at;
        self.0 .1.notify_all();
    }

    /// Waits until it is, or is no more, `at`: no test hangs on a thread that does not come.
    fn wait(&self, at: At, is: bool, long: Duration) -> bool {
        let (_at, out) = self.0 .1.wait_timeout_while(self.at(), long, |now| (*now == at) != is).unwrap();
        !out.timed_out()
    }

    fn pass(&self) {
        let armed = *self.at() == At::Armed;
        if armed {
            self.set(At::Stopped);
            assert!(self.wait(At::Stopped, false, Duration::from_secs(60)), "nobody let the thread go on");
        }
    }

    /// Runs `work` on a thread of its own until it stops here.
    fn stop<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
        self.set(At::Armed);
        let thread = std::thread::spawn(work);
        assert!(self.wait(At::Stopped, true, Duration::from_secs(30)), "the thread did not come to the gate");
        thread
    }

    fn go(&self) {
        self.set(At::Open);
    }
}

/// Files with three gates: when a place is known and its file is about to be read, when it is about to be written, and
/// when it has just been written.
#[derive(Clone)]
struct Gated<F> {
    files: F,
    reading: Gate,
    writing: Gate,
    written: Gate,
}

impl<F: Files> Gated<F> {
    fn new(files: F) -> Gated<F> {
        Gated { files, reading: Gate::default(), writing: Gate::default(), written: Gate::default() }
    }
}

impl<F: Files> Files for Gated<F> {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        self.files.write(file, bytes)
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(file, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        self.files.place(file, make)
    }

    fn read_at(&self, file: &str, place: &FilePlace) -> Result<Vec<u8>, Error> {
        self.reading.pass();
        self.files.read_at(file, place)
    }

    fn write_at(&self, file: &str, place: &FilePlace, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.writing.pass();
        self.files.write_at(file, place, bytes, &mut || {
            published();
            self.written.pass();
        })
    }
}

/// A folder of the test's own with a session's folder and the folder `logs` in it, whose folder `deep` is opened too: a
/// file in `deep` has two names.
struct Disk {
    root: PathBuf,
    folders: Folders,
}

impl Disk {
    fn new(name: &str) -> Disk {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-p3-places-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("session")).expect("a test folder");
        std::fs::create_dir_all(root.join("logs/deep")).expect("a test folder");
        let folders = Folders::new(&root.join("session")).unwrap();
        assert_eq!(folders.grant(&root.join("logs")).unwrap(), "logs");
        assert_eq!(folders.grant(&root.join("logs/deep")).unwrap(), "deep");
        Disk { root, folders }
    }

    fn put(&self, file: &str, bytes: &[u8]) {
        std::fs::write(self.root.join(file), bytes).unwrap();
    }

    fn get(&self, file: &str) -> Vec<u8> {
        std::fs::read(self.root.join(file)).unwrap()
    }

    /// Nothing but these files is in the folder: no write leaves one of its own.
    fn holds(&self, folder: &str, files: &[&str]) {
        let entries = std::fs::read_dir(self.root.join(folder)).unwrap().map(|entry| entry.unwrap().file_name());
        let mut found: Vec<String> = entries.map(|name| name.into_string().unwrap()).collect();
        found.sort();
        assert_eq!(found, files);
    }

    /// Ends the test once nothing holds the folders.
    fn end(self) {
        drop(self.folders);
        std::fs::remove_dir_all(self.root).expect("nothing holds a folder any more");
    }
}

/// The command layer of a new session.
fn layer() -> CommandLayer<JournalStore> {
    let journal = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk takes a session");
    let k = common::kernel();
    let secret = Secret::fixed(SECRET);
    CommandLayer::new(k.clone(), Table::h08(), secret, journal, "s1", k.solved(), ProtectedSet::none())
}

fn store(layer: &CommandLayer<JournalStore>, files: impl Files + 'static) -> DocumentStore {
    let history = layer.store().history_reader();
    DocumentStore::new(common::kernel(), Table::h08(), history, Box::new(files), SESSION_FILE)
}

/// A session's documents over `files`, its own log in `own` and its places in `places`.
fn session(files: impl Files + 'static, own: &MemFiles, places: &Places) -> SharedDocuments {
    let mut store = store(&layer(), files);
    store.set_session_files(Box::new(own.clone()));
    store.set_places(places.clone());
    SharedDocuments::new(store)
}

fn alone(files: impl Files + 'static) -> SharedDocuments {
    session(files, &MemFiles::new(), &Places::default())
}

fn id(answer: &Value) -> String {
    answer.get("document").and_then(Value::as_str).expect("a document").to_owned()
}

fn refusal<T: std::fmt::Debug>(answer: Result<T, Error>) -> &'static str {
    answer.expect_err("a refusal").code
}

/// A new script with the contents `contents`.
fn script(docs: &mut SharedDocuments, contents: &[u8]) -> String {
    let id = id(&docs.create(DocumentKind::Script).unwrap());
    docs.with(|store| store.edit(&id, contents)).unwrap();
    id
}

fn field(docs: &SharedDocuments, document: &str, name: &str) -> Value {
    docs.with(|store| store.document(document)).unwrap().get(name).cloned().unwrap_or(Value::Null)
}

/// Rule 1, R2-01: an export has its file from before the write until its thread has ended. No save takes the file
/// meanwhile, under any of its names, so none is told as done and then written over.
#[test]
fn no_save_takes_the_file_of_an_export_that_is_under_way() {
    let disk = Disk::new("export");
    let files = Gated::new(disk.folders.clone());
    let mut docs = alone(files.clone());
    let log = id(&docs.create(DocumentKind::Log).unwrap());
    let mut worker = docs.worker(Arc::default());
    let export = files.writing.stop(move || worker.export(LogFormat::Log, "logs/deep/x.c600log"));
    let mut names = vec!["logs/deep/x.c600log", "deep/x.c600log"];
    if cfg!(windows) {
        names.push("deep/X.c600log");
    }
    for name in names {
        let answer = docs.save_as(&log, name);
        assert_eq!(answer.map_err(|e| e.code), Err(code::ARGUMENT_FORM), "{name}: the export has the file");
    }
    files.writing.go();
    export.join().unwrap().unwrap();
    // The export is over, so its file is free, and a save of it stays.
    docs.save_as(&log, "deep/x.c600log").unwrap();
    let saved = disk.get("logs/deep/x.c600log");
    assert_eq!(Value::String(c600_digest::sha256_hex(&saved)), field(&docs, &log, "sha256"));
    // The other way round: a document has the file, and no export takes it.
    assert_eq!(refusal(docs.export(LogFormat::Log, "logs/deep/x.c600log")), code::ARGUMENT_FORM);
    assert_eq!(disk.get("logs/deep/x.c600log"), saved);
    disk.holds("logs/deep", &["x.c600log"]);
    drop((docs, files));
    disk.end();
}

/// Rule 1, R2-01 again, across sessions: the thread of a session that ended still has its file, and the session after it
/// saves nothing there until the thread has ended.
#[test]
fn the_thread_of_an_ended_session_keeps_its_file_from_the_next_session() {
    let disk = Disk::new("retired");
    let (places, files) = (Places::default(), Gated::new(disk.folders.clone()));
    let first = session(files.clone(), &MemFiles::new(), &places);
    let mut worker = first.worker(Arc::default());
    let export = files.writing.stop(move || worker.export(LogFormat::Log, "deep/x.c600log"));
    drop(first);

    let mut next = session(disk.folders.clone(), &MemFiles::new(), &places);
    let log = id(&next.create(DocumentKind::Log).unwrap());
    let answer = next.save_as(&log, "logs/deep/x.c600log");
    assert_eq!(answer.map_err(|e| e.code), Err(code::ARGUMENT_FORM), "the ended session's export has the file");
    files.writing.go();
    export.join().unwrap().unwrap();
    next.save_as(&log, "logs/deep/x.c600log").unwrap();
    assert_eq!(text(&c600_digest::sha256_hex(&disk.get("logs/deep/x.c600log"))), field(&next, &log, "sha256"));
    drop((next, files));
    disk.end();
}

/// Rule 1, R2-04: a file that two rows reach at once gets one document: while one opens or saves it, the other is refused,
/// and afterwards an open gives the document that has it.
#[test]
fn a_file_that_two_rows_reach_at_once_has_one_document() {
    let disk = Disk::new("two");
    disk.put("logs/deep/a.6cs", b"one");
    let files = Gated::new(disk.folders.clone());
    let mut docs = alone(files.clone());
    let other = script(&mut docs, b"other");

    // Two opens, and an open against a Save As.
    let mut opening = docs.clone();
    let open = files.reading.stop(move || opening.open("logs/deep/a.6cs"));
    let answer = docs.open("deep/a.6cs");
    assert_eq!(answer.map_err(|e| e.code), Err(code::ARGUMENT_FORM), "the first open has the file");
    assert_eq!(refusal(docs.save_as(&other, "deep/a.6cs")), code::ARGUMENT_FORM);
    files.reading.go();
    let a = id(&open.join().unwrap().unwrap());
    let again = docs.open("deep/a.6cs").unwrap();
    assert_eq!((id(&again), again.get("made")), (a, Some(&Value::Bool(false))));
    assert_eq!(docs.with(|store| store.open_documents().len()), 2);
    assert_eq!(disk.get("logs/deep/a.6cs"), b"one");

    // A Save As against an open.
    let (mut saving, document) = (docs.clone(), other.clone());
    let save = files.writing.stop(move || saving.save_as(&document, "deep/b.6cs"));
    disk.put("logs/deep/b.6cs", b"another program's");
    assert_eq!(refusal(docs.open("logs/deep/b.6cs")), code::ARGUMENT_FORM);
    files.writing.go();
    save.join().unwrap().unwrap();
    assert_eq!(id(&docs.open("logs/deep/b.6cs").unwrap()), other);
    assert_eq!(docs.with(|store| store.open_documents().len()), 2);
    drop((docs, files));
    disk.end();
}

/// Rule 2, R2-05: a save that ends late is recorded for the opening it was made for and no other: a document that was
/// closed and opened again under the same id keeps its own file, contents and digest.
#[test]
fn a_late_save_changes_no_other_opening_of_the_document() {
    let disk = Disk::new("late");
    disk.put("logs/a.6cs", b"one");
    let files = Gated::new(disk.folders.clone());
    let mut docs = alone(files.clone());
    let a = id(&docs.open("logs/a.6cs").unwrap());
    let first = field(&docs, &a, "number");
    docs.with(|store| store.edit(&a, b"two")).unwrap();
    let (mut saving, document) = (docs.clone(), a.clone());
    let save = files.writing.stop(move || saving.save_as(&document, "logs/b.6cs"));
    docs.close(&a, true).unwrap();
    assert_eq!(id(&docs.open("logs/a.6cs").unwrap()), a);
    files.writing.go();
    let saved = save.join().unwrap().unwrap();
    assert_eq!(field(&docs, &a, "file"), text("logs/a.6cs"), "the new opening has its own file");
    assert_eq!((field(&docs, &a, "contents"), field(&docs, &a, "dirty")), (text("one"), Value::Bool(false)));
    assert_ne!(field(&docs, &a, "number"), first, "an opening has a number of its own");
    // The file was written, for a document that is open no more.
    assert_eq!(disk.get("logs/b.6cs"), b"two");
    assert_eq!((saved.get("document"), saved.get("file")), (Some(&Value::Null), Some(&text("logs/b.6cs"))));
    assert_eq!(saved.get("sha256"), Some(&text(&c600_digest::sha256_hex(b"two"))));
    assert_ne!(id(&docs.open("logs/b.6cs").unwrap()), a, "the file it wrote has no document yet");
    drop((docs, files));
    disk.end();
}

/// Rule 2, R2-05 again: saves of one document run one after the other, so the last one's bytes are the file's.
#[test]
fn saves_of_one_document_keep_their_order() {
    let disk = Disk::new("order");
    disk.put("logs/a.6cs", b"zero");
    let files = Gated::new(disk.folders.clone());
    let mut docs = alone(files.clone());
    let a = id(&docs.open("logs/a.6cs").unwrap());
    docs.with(|store| store.edit(&a, b"one")).unwrap();
    let (mut one, mut two, document) = (docs.clone(), docs.clone(), a.clone());
    let first = files.writing.stop(move || one.save(&document));
    docs.with(|store| store.edit(&a, b"two")).unwrap();
    let edited = field(&docs, &a, "edit");
    let document = a.clone();
    let second = std::thread::spawn(move || two.save(&document));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(disk.get("logs/a.6cs"), b"zero", "the second save waits for the first");
    files.writing.go();
    let first = first.join().unwrap().unwrap();
    let second = second.join().unwrap().unwrap();
    assert_eq!(first.get("sha256"), Some(&text(&c600_digest::sha256_hex(b"one"))));
    assert_eq!((second.get("edit"), second.get("dirty")), (Some(&edited), Some(&Value::Bool(false))));
    assert_eq!(disk.get("logs/a.6cs"), b"two");
    assert_eq!(field(&docs, &a, "dirty"), Value::Bool(false));
    drop((docs, files));
    disk.end();
}

/// Rule 3, R2-06: the folder that a file is in is held from the look at it until the work has ended. Windows moves it to no
/// other name meanwhile. Elsewhere it moves, and another folder that takes its name is neither read nor written.
#[test]
fn the_folder_of_a_file_is_the_same_until_the_work_has_ended() {
    let disk = Disk::new("moved");
    disk.put("logs/deep/a.6cs", b"mine");
    let (deep, moved) = (disk.root.join("logs/deep"), disk.root.join("moved"));
    // Only `logs` is open here, so that nothing but the work holds `deep`.
    drop(disk.folders);
    let folders = Folders::new(&disk.root.join("session")).unwrap();
    folders.grant(&disk.root.join("logs")).unwrap();
    let files = Gated::new(folders.clone());
    for what in ["open", "save_as", "export"] {
        let mut docs = alone(files.clone());
        let document = script(&mut docs, b"text");
        let mut work = docs.clone();
        let gate = if what == "open" { &files.reading } else { &files.writing };
        let work = gate.stop(move || match what {
            "open" => work.open("logs/deep/a.6cs"),
            "save_as" => work.save_as(&document, "logs/deep/b.6cs"),
            _ => work.export(LogFormat::Log, "logs/deep/c.c600log"),
        });
        let went = std::fs::rename(&deep, &moved);
        if went.is_ok() {
            std::fs::create_dir(&deep).unwrap();
            std::fs::write(deep.join("a.6cs"), b"another's").unwrap();
        }
        gate.go();
        let answer = work.join().unwrap();
        assert_eq!(went.is_ok(), cfg!(unix), "{what}: {went:?}");
        if went.is_ok() {
            assert!(answer.is_err(), "{what}: {answer:?}");
            assert_eq!(std::fs::read_dir(&deep).unwrap().count(), 1, "{what}: the other folder is untouched");
            std::fs::remove_dir_all(&deep).unwrap();
            std::fs::rename(&moved, &deep).unwrap();
            continue;
        }
        let answer = answer.unwrap();
        if what == "open" {
            assert_eq!(field(&docs, &id(&answer), "contents"), text("mine"));
        } else {
            let file = answer.get("file").and_then(Value::as_str).unwrap();
            let bytes = std::fs::read(disk.root.join(file)).unwrap();
            assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&bytes))), "{what}");
        }
        // Once the document is closed the folder moves again.
        drop(docs);
        std::fs::rename(&deep, &moved).unwrap_or_else(|e| panic!("{what}: {e}"));
        std::fs::rename(&moved, &deep).unwrap();
    }
    drop((files, folders));
    std::fs::remove_dir_all(disk.root).unwrap();
}

/// Files whose writes go through and are then told as gone to a folder that has been moved.
#[derive(Clone)]
struct Moving(MemFiles);

impl Files for Moving {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.0.read(file)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        self.0.write(file, bytes)?;
        let detail = format!("`{file}` was written to a folder that has been moved");
        Err(Error::new(c600_session::code::DISK_FULL, detail))
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        self.0.create(file, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.0.exists(file)
    }
}

/// Rule 3: a write that went to a folder that has been moved is no save: the document keeps its file and its changes.
#[test]
fn a_write_to_a_folder_that_moved_is_no_save() {
    let files = MemFiles::new();
    files.put("a.6cs", b"one");
    let mut docs = alone(Moving(files));
    let a = id(&docs.open("a.6cs").unwrap());
    docs.with(|store| store.edit(&a, b"two")).unwrap();
    for answer in [docs.save(&a), docs.save_as(&a, "b.6cs")] {
        assert!(answer.unwrap_err().detail.contains("a folder that has been moved"));
        assert_eq!((field(&docs, &a, "file"), field(&docs, &a, "dirty")), (text("a.6cs"), Value::Bool(true)));
    }
    // The place that the second one took is free again.
    let b = script(&mut docs, b"three");
    assert!(docs.save_as(&b, "b.6cs").unwrap_err().detail.contains("a folder that has been moved"));
}

/// Rule 4, R2-02: what an exit leaves unsaved comes back at the next opening of the session, byte for byte, under its old
/// name and without its file, however often the session is closed, until it is saved or discarded.
#[test]
fn unsaved_documents_come_back_until_they_are_saved_or_discarded() {
    let (own, files) = (MemFiles::new(), MemFiles::new());
    files.put("logs/a.6cs", b"on disk");
    files.put("logs/clean.6cs", b"clean");
    let opened = |own: &MemFiles| {
        let docs = session(files.clone(), own, &Places::default());
        docs.restore().unwrap();
        docs
    };
    let mut docs = opened(&own);
    let draft = script(&mut docs, b"// never saved \xff\x00\n");
    for file in ["logs/a.6cs", "logs/clean.6cs"] {
        docs.open(file).unwrap();
    }
    docs.with(|store| store.edit("logs/a.6cs", "// geändert\n".as_bytes())).unwrap();
    docs.exit().unwrap();
    drop(docs);

    for closed in 1..=2 {
        let mut docs = opened(&own);
        let open = docs.with(|store| store.open_documents().iter().map(|id| (*id).to_owned()).collect::<Vec<_>>());
        assert_eq!(open, ["logs/a.6cs", draft.as_str()], "after close {closed}");
        assert_eq!(docs.with(|store| store.unsaved()), 2);
        assert_eq!(field(&docs, "logs/a.6cs", "contents"), text("// geändert\n"));
        assert_eq!(field(&docs, "logs/a.6cs", "file"), Value::Null, "a name gives no right to a folder");
        let sha256 = text(&c600_digest::sha256_hex(b"// never saved \xff\x00\n"));
        assert_eq!((field(&docs, &draft, "sha256"), field(&docs, &draft, "contents")), (sha256, Value::Null));
        // A new document gets a name of its own, and the file it came from another one.
        assert_ne!(id(&docs.create(DocumentKind::Script).unwrap()), draft);
        assert_eq!(id(&docs.open("logs/a.6cs").unwrap()), "logs/a.6cs-2");
        docs.close("logs/a.6cs-2", false).unwrap();
        docs.close("untitled-2", true).unwrap();
        docs.exit().unwrap();
    }

    let mut docs = opened(&own);
    docs.save_as("logs/a.6cs", "logs/b.6cs").unwrap();
    docs.close(&draft, true).unwrap();
    docs.exit().unwrap();
    assert!(opened(&own).with(|store| store.open_documents().is_empty()), "each was saved or discarded");
    assert_eq!(files.get("logs/b.6cs").as_deref(), Some("// geändert\n".as_bytes()));
}

/// Rule 4: a log whose drafts do not come back is kept in a file beside it before anything is written over it, once; and a
/// log that is there and cannot be read now is not written over at all.
#[test]
fn a_log_that_does_not_read_is_kept_and_not_written_over() {
    let own = MemFiles::new();
    for _ in 0..2 {
        own.put(SESSION_FILE, b"no log at all");
        let mut docs = session(MemFiles::new(), &own, &Places::default());
        docs.restore().unwrap();
        docs.exit().unwrap();
        assert!(c600_log::read(&own.get(SESSION_FILE).unwrap()).is_ok());
        assert_eq!(own.get("session.unread-1.c600log").as_deref(), Some(b"no log at all".as_slice()));
        assert!(own.get("session.unread-2.c600log").is_none(), "one copy keeps it");
        let kept = docs.with(|store| store.drafts()).get("kept").cloned();
        assert_eq!(kept, Some(Value::Array(vec![text("session.unread-1.c600log")])));
    }

    // One draft of a kind that this version does not know stays in the copy, and the others come back.
    let mut log = c600_log::read(&own.get(SESSION_FILE).unwrap()).unwrap();
    for (id, kind) in [("untitled-1", "script"), ("untitled-2", "sketch")] {
        let identity = c600_log::DocumentIdentity::Untitled(id.to_owned());
        let (kind, contents) = (kind.to_owned(), id.as_bytes().to_vec());
        log.documents.push(c600_log::OpenDocument { identity, kind, saved: None, dirty: true, contents });
    }
    let bytes = c600_log::write(&log).unwrap();
    own.put(SESSION_FILE, &bytes);
    let docs = session(MemFiles::new(), &own, &Places::default());
    docs.restore().unwrap();
    assert_eq!(field(&docs, "untitled-1", "contents"), text("untitled-1"));
    assert_eq!(docs.with(|store| store.open_documents().len()), 1);
    assert_eq!(own.get("session.unread-2.c600log"), Some(bytes.clone()));

    // A file system error says nothing about the log: it stays, and so does the session's exit until it reads.
    let held = Held { files: own.clone(), held: Gate::default() };
    held.held.set(At::Armed);
    let mut docs = session(MemFiles::new(), &MemFiles::new(), &Places::default());
    docs.with(|store| store.set_session_files(Box::new(held.clone())));
    assert_eq!(refusal(docs.restore()), code::ARGUMENT_FORM);
    assert!(docs.with(|store| store.drafts()).get("unread").is_some_and(|unread| *unread != Value::Null));
    assert_eq!(refusal(docs.exit()), code::ARGUMENT_FORM);
    assert_eq!(refusal(docs.save(SESSION_DOCUMENT)), code::ARGUMENT_FORM);
    assert_eq!(own.get(SESSION_FILE), Some(bytes));
    held.held.go();
    docs.exit().unwrap();
    let log = c600_log::read(&own.get(SESSION_FILE).unwrap()).unwrap();
    assert_eq!(log.documents.len(), 1, "the draft is in the log that took the old one's place");
}

/// Files that another program holds while the gate is armed: they are there and do not read.
#[derive(Clone)]
struct Held {
    files: MemFiles,
    held: Gate,
}

impl Files for Held {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        match *self.held.at() {
            At::Open => self.files.read(file),
            _ => Err(Error::new(code::ARGUMENT_FORM, format!("`{file}` does not read: access denied"))),
        }
    }

    fn write(&self, file: &str, bytes: &[u8]) -> Result<(), Error> {
        self.files.write(file, bytes)
    }

    fn create(&self, file: &str, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(file, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }
}

/// Rule 6, R2-07: a session whose chosen log can no longer be written, because a session's journal came to lie in its
/// folder, still ends once nothing is unsaved: its own log takes it, and the answer says so.
#[test]
fn an_exit_whose_chosen_log_is_refused_uses_the_sessions_own() {
    let disk = Disk::new("exit");
    let own = MemFiles::new();
    let mut docs = session(disk.folders.clone(), &own, &Places::default());
    docs.save_as(SESSION_DOCUMENT, "logs/mine.c600log").unwrap();
    let draft = script(&mut docs, b"unsaved");
    disk.put("logs/journal", b"another session's");
    disk.put("logs/mine.c600log", b"and its log");
    assert_eq!(refusal(docs.exit()), code::NOT_GRANTED, "an unsaved text keeps the session open");
    docs.close(&draft, true).unwrap();
    let answer = docs.exit().expect("nothing is unsaved, so the session's own log is enough");
    assert_eq!(disk.get("logs/mine.c600log"), b"and its log");
    assert_eq!(answer.get("file"), Some(&text(SESSION_FILE)));
    let unwritten = answer.get("unwritten").unwrap();
    assert_eq!(unwritten.get("file"), Some(&text("logs/mine.c600log")));
    assert_eq!(unwritten.get("code"), Some(&text(code::NOT_GRANTED)));
    assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&own.get(SESSION_FILE).unwrap()))));
    // While both can be written, both are: a resume finds the drafts in the session's own log, wherever the solver keeps
    // the other one.
    std::fs::remove_file(disk.root.join("logs/journal")).unwrap();
    let draft = script(&mut docs, b"unsaved again");
    let both = docs.exit().unwrap();
    assert_eq!((both.get("file"), both.get("unwritten")), (Some(&text("logs/mine.c600log")), Some(&Value::Null)));
    let log = own.get(SESSION_FILE).unwrap();
    assert_eq!(disk.get("logs/mine.c600log"), log);
    assert_eq!(c600_log::read(&log).unwrap().documents[0].identity, c600_log::DocumentIdentity::Untitled(draft));
    drop(docs);
    disk.end();
}

/// Rule 8, R2-09: an export is told as done when its file has its name, with its digest, while its thread is still at work,
/// and the export after it waits for the thread.
#[test]
fn an_export_is_told_when_its_file_has_its_name() {
    let files = Gated::new(MemFiles::new());
    let mut layer = layer();
    let docs = SharedDocuments::new(store(&layer, files.clone()));
    layer.set_documents(Box::new(docs.clone()));
    let end = Arc::default();
    layer.set_document_worker(Box::new(docs.worker(Arc::clone(&end))), end);
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let mut export = |layer: &mut CommandLayer<JournalStore>, file: &str| {
        let args =
            [("destination", text(file)), ("format", text(LogFormat::Log.name())), ("history", text(WHOLE_SESSION))];
        let started = shell.invoke(layer, LOG_EXPORT_ROW, json::object(args)).unwrap();
        assert!(matches!(started.status, Status::Running(_)), "{:?}", started.status);
        started
    };
    // The jobs of the layer until this one's answer is there, for a while at most.
    let answer = |layer: &mut CommandLayer<JournalStore>, started: &c600_command::Receipt| {
        for _ in 0..500 {
            layer.run_jobs();
            let receipt = layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
            if let Status::Completed(done) = &receipt.status {
                return layer.document_result(&done.result.as_ref().unwrap().digest).cloned();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    };
    files.written.set(At::Armed);
    let first = export(&mut layer, "a.c600log");
    let told = answer(&mut layer, &first).expect("the export is told while its thread is still at work");
    let stopped = files.written.wait(At::Stopped, true, Duration::from_secs(30));
    assert!(stopped, "the thread is past the publication and still at work");
    let bytes = files.files.get("a.c600log").unwrap();
    assert_eq!(told.get("file"), Some(&text("a.c600log")));
    assert_eq!(told.get("sha256"), Some(&text(&c600_digest::sha256_hex(&bytes))));
    let second = export(&mut layer, "b.c600log");
    assert_eq!(answer(&mut layer, &second), None, "one thread runs the jobs");
    files.written.go();
    let second = answer(&mut layer, &second).expect("the second export runs once the first thread has ended");
    assert_eq!(second.get("file"), Some(&text("b.c600log")));
}
