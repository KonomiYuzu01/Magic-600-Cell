//! K2 P3's rule of places: within the program no operation overwrites a file that a document, a save, an export or a
//! session's log has, and no text is lost by a close, a resume or a late thread. Each test stops a thread at the point
//! where another operation could take its file, its document or its folder, and looks at what the files hold afterwards.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c600_command::{
    code, Caller, CancelReason, CommandLayer, DocumentKind, Documents, Error, LogFormat, Secret, Shell, Status, Table,
    LOG_CHECK_ROW, LOG_EXPORT_ROW, RECORD_FILE_ROW, SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::MemDisk;
use c600_session::documents::{
    on_points, DocumentStore, FilePlace, Files, Folders, FsFiles, MemFiles, Place, Places, Point, SharedDocuments,
    Version,
};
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
/// when it has just been written. While `broken` is armed, a write breaks its thread.
#[derive(Clone)]
struct Gated<F> {
    files: F,
    reading: Gate,
    writing: Gate,
    written: Gate,
    lookup: Gate,
    broken: Gate,
}

impl<F: Files> Gated<F> {
    fn new(files: F) -> Gated<F> {
        Gated {
            files,
            reading: Gate::default(),
            writing: Gate::default(),
            written: Gate::default(),
            lookup: Gate::default(),
            broken: Gate::default(),
        }
    }
}

impl<F: Files> Files for Gated<F> {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.reading.pass();
        self.files.read(file)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        if !make && file == SESSION_FILE && *self.lookup.at() == At::Armed {
            self.lookup.pass();
            return Err(Error::new(code::ARGUMENT_FORM, "log lookup failed"));
        }
        self.files.place(file, make)
    }

    fn read_at(&self, file: &str, place: &FilePlace) -> Result<Vec<u8>, Error> {
        self.reading.pass();
        self.files.read_at(file, place)
    }

    fn digest_at(&self, file: &str, place: &FilePlace) -> Result<String, Error> {
        self.reading.pass();
        self.files.digest_at(file, place)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.writing.pass();
        assert!(*self.broken.at() != At::Armed, "the write breaks");
        self.files.write_at(place, bytes, &mut || {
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

/// The document `id` and the digest of its file, as a solver is shown them.
fn shown(docs: &SharedDocuments, id: &str) -> (Value, String) {
    let looked = docs.on_disk(id).unwrap();
    let sha256 = looked.get("disk").and_then(|disk| disk.get("sha256")).and_then(Value::as_str).unwrap().to_owned();
    (docs.with(|store| store.mark(id)).unwrap(), sha256)
}

/// From now on this thread stops at `gate` when the document service passes `point` on it.
fn stop_at(point: Point, gate: &Gate) {
    let gate = gate.clone();
    on_points(Some(Box::new(move |at| {
        if at == point {
            gate.pass();
        }
        true
    })));
}

/// What `work` answers on a thread of its own, or `None` when it does not end while the test holds its gate.
fn ends<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (done, answer) = channel();
    std::thread::spawn(move || done.send(work()));
    answer.recv_timeout(Duration::from_secs(20)).ok()
}

/// A session of the command layer over `files`, whose document jobs run on a thread of their own.
struct Served {
    layer: CommandLayer<JournalStore>,
    docs: SharedDocuments,
    shell: Shell,
}

impl Served {
    fn new(files: impl Files + 'static) -> Served {
        Served::over(files, MemFiles::new())
    }

    fn over(files: impl Files + 'static, own: impl Files + 'static) -> Served {
        let mut layer = layer();
        let mut store = store(&layer, files);
        store.set_session_files(Box::new(own));
        let docs = SharedDocuments::new(store);
        layer.set_documents(Box::new(docs.clone()));
        let end = Arc::default();
        layer.set_document_worker(Box::new(docs.worker(Arc::clone(&end))), end);
        Served { layer, docs, shell: Shell::new(Secret::fixed(SECRET), "shell") }
    }

    fn export(&mut self, file: &str) -> c600_command::Receipt {
        let args =
            [("destination", text(file)), ("format", text(LogFormat::Log.name())), ("history", text(WHOLE_SESSION))];
        self.shell.invoke(&mut self.layer, LOG_EXPORT_ROW, json::object(args)).unwrap()
    }

    /// The record of the session's solve as a file (K2 SM-11).
    fn record(&mut self, file: &str) -> c600_command::Receipt {
        let record = json::object([("entry", Value::Null), ("solve", Value::Int(0))]);
        let args = [("destination", text(file)), ("record", record), ("words", Value::Bool(false))];
        self.shell.invoke(&mut self.layer, RECORD_FILE_ROW, json::object(args)).unwrap()
    }

    /// An export to `file`, or a check of it.
    fn job(&mut self, row: &str, file: &str) -> c600_command::Receipt {
        match row {
            LOG_EXPORT_ROW => self.export(file),
            _ => self.shell.invoke(&mut self.layer, row, json::object([("file", text(file))])).unwrap(),
        }
    }

    fn outcome(&self, started: &c600_command::Receipt) -> Status {
        self.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request).status
    }

    /// The service's answer of a completed job.
    fn answer(&self, started: &c600_command::Receipt) -> Value {
        let Status::Completed(done) = self.outcome(started) else { panic!("{:?}", self.outcome(started)) };
        self.layer.document_result(&done.result.as_ref().unwrap().digest).unwrap().clone()
    }

    /// Runs the layer's jobs until `started` has its outcome.
    fn finish(&mut self, started: &c600_command::Receipt) -> Status {
        for _ in 0..5000 {
            self.layer.run_jobs();
            match self.outcome(started) {
                Status::Running(_) => std::thread::sleep(Duration::from_millis(2)),
                status => return status,
            }
        }
        panic!("the job does not end");
    }
}

/// R3-01: an export has its file from the moment that its row is admitted until it has told its outcome, under every name of
/// the file and however long its job waits. A save cannot take the file meanwhile and be written over once its document is
/// closed. An export whose file is another's is refused at once, and one that was stopped gives its file back at once.
#[test]
fn an_export_has_its_file_from_its_admission() {
    for name in ["logs/deep/x.c600log", "deep/x.c600log"] {
        let disk = Disk::new(if name.starts_with("logs") { "admitted" } else { "admitted-alias" });
        let mut f = Served::new(disk.folders.clone());
        let log = id(&f.docs.create(DocumentKind::Log).unwrap());
        f.docs.with(|store| store.edit(&log, b"the newer text")).unwrap();
        let export = f.export("logs/deep/x.c600log");
        assert!(matches!(export.status, Status::Running(_)), "{:?}", export.status);
        // The job has not begun.
        let saved = f.docs.save_as(&log, name);
        if saved.is_ok() {
            f.docs.close(&log, false).unwrap();
            let _ = f.finish(&export);
            assert_eq!(disk.get("logs/deep/x.c600log"), b"the newer text", "an older export wrote over a saved text");
        }
        assert_eq!(refusal(saved), code::ARGUMENT_FORM, "{name}: the export has the file");
        assert!(matches!(f.finish(&export), Status::Completed(_)));
        let exported = disk.get("logs/deep/x.c600log");
        assert_eq!(f.answer(&export).get("sha256"), Some(&text(&c600_digest::sha256_hex(&exported))));

        // Its outcome was told, so the file is free; and then it is the document's, and no export is admitted to it.
        f.docs.save_as(&log, name).unwrap();
        let refused = f.export("logs/deep/x.c600log");
        assert!(matches!(&refused.status, Status::Refused(e) if e.code == code::ARGUMENT_FORM), "{:?}", refused.status);
        assert!(f.layer.live_jobs().is_empty(), "nothing is converted for it");
        assert_eq!(disk.get("logs/deep/x.c600log"), b"the newer text");

        // A stopped export.
        let export = f.export("logs/y.c600log");
        let Status::Running(job) = export.status else { panic!("{:?}", export.status) };
        assert_eq!(refusal(f.docs.save_as(&log, "logs/y.c600log")), code::ARGUMENT_FORM);
        f.shell.invoke(&mut f.layer, "job.stop", json::object([("job", Value::Int(job as i64))])).unwrap();
        f.docs.save_as(&log, "logs/y.c600log").unwrap();
        f.layer.run_jobs();
        assert_eq!(disk.get("logs/y.c600log"), b"the newer text");
        drop(f);
        disk.end();
    }
}

/// R3-01 for the live session: its Save As has the destination before the session is converted, so a document that is saved
/// there meanwhile is refused and not written over after its close.
#[test]
fn a_save_of_the_session_has_its_destination_before_it_converts() {
    let docs = alone(MemFiles::new());
    let (placed, mut saving) = (Gate::default(), docs.clone());
    let gate = placed.clone();
    let save = placed.stop(move || {
        stop_at(Point::Taken, &gate);
        saving.save_as(SESSION_DOCUMENT, "x.c600log")
    });
    let mut docs = docs;
    let log = id(&docs.create(DocumentKind::Log).unwrap());
    assert_eq!(refusal(docs.save_as(&log, "x.c600log")), code::ARGUMENT_FORM, "the session's Save As has the file");
    placed.go();
    save.join().unwrap().unwrap();
}

/// R3-02: while a save of a document is under way no file has its text for certain, though the text is again the one that
/// was saved last: a close asks, and an exit keeps the text. Afterwards the bytes in the file say it.
#[test]
fn a_document_is_unsaved_while_a_save_of_it_is_under_way() {
    for what in ["close", "exit"] {
        let (disk, own) = (Disk::new(&format!("revert-{what}")), MemFiles::new());
        disk.put("logs/a.6cs", b"one");
        let files = Gated::new(disk.folders.clone());
        let mut docs = session(files.clone(), &own, &Places::default());
        let a = id(&docs.open("logs/a.6cs").unwrap());
        docs.with(|store| store.edit(&a, b"two")).unwrap();
        let (mut saving, document) = (docs.clone(), a.clone());
        let save = files.writing.stop(move || saving.save(&document));
        docs.with(|store| store.edit(&a, b"one")).unwrap();
        assert_eq!(field(&docs, &a, "dirty"), Value::Bool(true), "the save takes these bytes out of the file");
        assert_eq!(docs.with(|store| store.unsaved()), 1);
        if what == "close" {
            assert_eq!(refusal(docs.close(&a, false)), code::CONFIRMATION_REQUIRED);
        } else {
            docs.exit().unwrap();
        }
        files.writing.go();
        save.join().unwrap().unwrap();
        assert_eq!(disk.get("logs/a.6cs"), b"two");
        assert_eq!(field(&docs, &a, "dirty"), Value::Bool(true), "the file has the other text");
        docs.with(|store| store.edit(&a, b"two")).unwrap();
        assert_eq!(field(&docs, &a, "dirty"), Value::Bool(false));
        drop((docs, files));
        if what == "exit" {
            let next = session(MemFiles::new(), &own, &Places::default());
            next.restore().unwrap();
            assert_eq!(field(&next, &a, "contents"), text("one"), "the text comes back");
        }
        disk.end();
    }
}

/// Files that take no write while the gate is armed, and keep what they have.
#[derive(Clone)]
struct Full {
    files: MemFiles,
    full: Gate,
}

impl Files for Full {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        let file = place.name();
        match *self.full.at() {
            At::Open => self.files.write_at(place, bytes, published),
            _ => Err(Error::new(c600_session::code::DISK_FULL, format!("`{file}` was not written: the disk is full"))),
        }
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }
}

/// R3-02: after a save that failed the bytes that are in the file say whether the document is saved, not the ones that were
/// there before.
#[test]
fn a_save_that_failed_leaves_the_file_to_say_what_is_saved() {
    let files = Full { files: MemFiles::new(), full: Gate::default() };
    files.files.put("a.6cs", b"one");
    let mut docs = alone(files.clone());
    let a = id(&docs.open("a.6cs").unwrap());
    let dirty = |docs: &SharedDocuments, contents: &[u8]| {
        docs.with(|store| store.edit("a.6cs", contents)).unwrap();
        field(docs, "a.6cs", "dirty") == Value::Bool(true)
    };
    assert!(dirty(&docs, b"two"));
    files.full.set(At::Armed);
    assert_eq!(refusal(docs.save(&a)), c600_session::code::DISK_FULL);
    assert!(dirty(&docs, b"two"));
    assert!(!dirty(&docs, b"one"), "the file still has it");
    // Another program changed the file: a save does not write over that one's bytes, and says so (K2 P4-30).
    files.files.put("a.6cs", b"another's");
    assert_eq!(refusal(docs.save(&a)), code::CONFIRMATION_REQUIRED);
    assert!(dirty(&docs, b"one"), "no file has it any more");
    files.full.go();
    assert_eq!(refusal(docs.save(&a)), code::CONFIRMATION_REQUIRED);
    assert_eq!(refusal(docs.save_as(&a, "a.6cs")), code::CONFIRMATION_REQUIRED);
    assert_eq!(files.files.get("a.6cs").as_deref(), Some(&b"another's"[..]));
    // The solver saw that text and keeps the document's own (K2 A-01).
    let (mark, sha256) = shown(&docs, &a);
    docs.choose(&mark, &sha256, Version::Text).unwrap();
    assert!(dirty(&docs, b"one"), "a choice writes nothing");
    docs.save(&a).unwrap();
    assert!(!dirty(&docs, b"one"));
}

/// R3-03: the session's own log is written by the session's save and exit alone, which bring back what it holds first. No
/// Save As and no export takes it, the live session's own Save As included, also where the session's files lie with the
/// documents, before the session has looked at its log, and under another name of it.
#[test]
fn nothing_but_the_sessions_own_save_writes_its_log() {
    let mut log = c600_log::read(&{
        let own = MemFiles::new();
        session(MemFiles::new(), &own, &Places::default()).exit().unwrap();
        own.get(SESSION_FILE).unwrap()
    })
    .unwrap();
    let identity = c600_log::DocumentIdentity::Untitled("untitled-7".to_owned());
    let contents = b"only here".to_vec();
    let draft = c600_log::OpenDocument { identity, kind: "script".to_owned(), saved: None, dirty: true, contents };
    log.documents.push(draft);
    let bytes = c600_log::write(&log).unwrap();

    // It is there and does not read, and nobody set files of the session's own.
    for looked in [false, true] {
        let held = Held { files: MemFiles::new(), held: Gate::default() };
        held.files.put(SESSION_FILE, &bytes);
        held.held.set(At::Armed);
        let mut docs = SharedDocuments::new(store(&layer(), held.clone()));
        if looked {
            assert_eq!(refusal(docs.restore()), code::ARGUMENT_FORM);
        }
        let other = id(&docs.create(DocumentKind::Log).unwrap());
        for what in ["session", "document", "export", "save"] {
            let answer = match what {
                "session" => docs.save_as(SESSION_DOCUMENT, SESSION_FILE),
                "document" => docs.save_as(&other, SESSION_FILE),
                "export" => docs.export(LogFormat::Log, SESSION_FILE),
                _ => docs.save(SESSION_DOCUMENT),
            };
            assert_eq!(held.files.get(SESSION_FILE), Some(bytes.clone()), "{what}, looked at: {looked}");
            assert_eq!(refusal(answer), code::ARGUMENT_FORM, "{what}, looked at: {looked}");
        }
        held.held.go();
        docs.exit().unwrap();
        assert_eq!(
            field(&docs, "untitled-7", "contents"),
            text("only here"),
            "it came back before it was written over"
        );
    }

    // On a disk its folder is open under two names, and Windows reads a name in either case.
    let disk = Disk::new("own-log");
    disk.put("logs/deep/s.c600log", &bytes);
    let history = layer().store().history_reader();
    let files = Box::new(disk.folders.clone());
    let mut docs =
        SharedDocuments::new(DocumentStore::new(common::kernel(), Table::h08(), history, files, "logs/deep/s.c600log"));
    let mut names = vec!["logs/deep/s.c600log", "deep/s.c600log"];
    if cfg!(windows) {
        names.push("deep/S.c600log");
    }
    for name in names {
        let answer = docs.save_as(SESSION_DOCUMENT, name);
        assert_eq!(disk.get("logs/deep/s.c600log"), bytes, "{name}");
        assert_eq!(refusal(answer), code::ARGUMENT_FORM, "{name}");
    }
    docs.exit().unwrap();
    assert_eq!(field(&docs, "untitled-7", "contents"), text("only here"));
    drop(docs);
    disk.end();
}

/// R3-04: a document that was never saved is a draft, whatever else a log says of it: the frozen reader accepts one that is
/// not `dirty`, and its text is nowhere else. One of a kind that this version does not know stays in a copy of the log.
#[test]
fn a_document_that_was_never_saved_comes_back_whatever_the_log_calls_it() {
    let own = MemFiles::new();
    session(MemFiles::new(), &own, &Places::default()).exit().unwrap();
    let mut log = c600_log::read(&own.get(SESSION_FILE).unwrap()).unwrap();
    for (id, kind) in [("untitled-1", "script"), ("untitled-2", "sketch")] {
        let identity = c600_log::DocumentIdentity::Untitled(id.to_owned());
        let (kind, contents) = (kind.to_owned(), id.as_bytes().to_vec());
        log.documents.push(c600_log::OpenDocument { identity, kind, saved: None, dirty: false, contents });
    }
    let bytes = c600_log::write(&log).unwrap();
    assert_eq!(c600_log::read(&bytes).unwrap().documents.len(), 2, "the reader accepts them");
    own.put(SESSION_FILE, &bytes);
    for cycle in 1..=2 {
        let mut docs = session(MemFiles::new(), &own, &Places::default());
        docs.restore().unwrap();
        let open = docs.with(|store| store.open_documents().iter().map(|id| (*id).to_owned()).collect::<Vec<_>>());
        assert_eq!(open, ["untitled-1"], "opening {cycle}");
        assert_eq!(field(&docs, "untitled-1", "contents"), text("untitled-1"));
        assert_eq!(field(&docs, "untitled-1", "dirty"), Value::Bool(true));
        assert_eq!(own.get("session.unread-1.c600log"), Some(bytes.clone()), "the copy keeps the other one");
        docs.exit().unwrap();
    }
}

/// R3-05: a file that is getting its name holds up the files of its own folder, by whatever name that is reached, and no
/// others: an exit ends while an export hangs in another folder. In the same folder it waits a while and goes without.
#[test]
fn an_exit_waits_for_no_other_folder_and_never_without_a_limit() {
    let disk = Disk::new("naming");
    let mut store = store(&layer(), disk.folders.clone());
    store.set_session_files(Box::new(FsFiles::inside(&disk.root.join("session"), "saves").unwrap()));
    let mut docs = SharedDocuments::new(store);
    docs.save_as(SESSION_DOCUMENT, "deep/mine.c600log").unwrap();
    let (names, mut exporting) = (Gate::default(), docs.clone());
    for (file, held) in [("logs/x.c600log", false), ("logs/deep/x.c600log", true)] {
        let gate = names.clone();
        let mut export = exporting.clone();
        let export = names.stop(move || {
            stop_at(Point::Names, &gate);
            export.export(LogFormat::Log, file)
        });
        let mut leaving = docs.clone();
        let answer = ends(move || leaving.exit()).expect("the exit ends while the export hangs").unwrap();
        let unwritten = answer.get("unwritten").and_then(|unwritten| unwritten.get("code")).cloned();
        assert_eq!(unwritten, held.then(|| text(code::LANE_FULL)), "{file}");
        assert!(disk.root.join("session/saves").join(SESSION_FILE).is_file());
        names.go();
        export.join().unwrap().unwrap();
    }
    assert_eq!(docs.exit().unwrap().get("unwritten"), Some(&Value::Null));
    exporting.close("none", false).unwrap_err();
    drop((docs, exporting));
    disk.end();
}

/// The files of a disk whose jobs stop when a file has its name and its folder is about to be looked at once more.
#[derive(Clone)]
struct Checked {
    point: Point,
    files: Folders,
    checks: Gate,
}

impl Files for Checked {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        self.files.place(file, make)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        stop_at(self.point, &self.checks);
        self.files.write_at(place, bytes, published)
    }
}

/// R3-06: an export's outcome is told as soon as its file has its name. A session that ends while the thread still looks at
/// the folder has the answer, with the digest of what is in the file. What that look finds is said apart, and later.
#[test]
fn an_export_is_told_at_its_name_and_a_moved_folder_later() {
    let disk = Disk::new("told");
    // Only `logs` is open here, so that nothing but the work holds `deep`.
    drop(disk.folders);
    let folders = Folders::new(&disk.root.join("session")).unwrap();
    folders.grant(&disk.root.join("logs")).unwrap();
    let files = Checked { point: Point::Checks, files: folders.clone(), checks: Gate::default() };
    let mut f = Served::new(files.clone());
    files.checks.set(At::Armed);
    let export = f.export("logs/deep/x.c600log");
    f.layer.run_jobs();
    assert!(files.checks.wait(At::Stopped, true, Duration::from_secs(30)), "the thread came to the folder's check");
    f.layer.end_document_jobs();
    let answer = f.answer(&export);
    let (deep, moved) = (disk.root.join("logs/deep"), disk.root.join("moved"));
    assert_eq!(
        answer.get("sha256"),
        Some(&text(&c600_digest::sha256_hex(&std::fs::read(deep.join("x.c600log")).unwrap())))
    );
    let went = std::fs::rename(&deep, &moved);
    assert_eq!(went.is_ok(), cfg!(unix), "{went:?}");
    assert_eq!(f.docs.with(|store| store.moved()), Value::Array(Vec::new()), "nothing was found yet");
    files.checks.go();
    let expected = usize::from(went.is_ok());
    let found = |f: &Served| f.docs.with(|store| store.moved()).as_array().unwrap().len();
    for _ in 0..500 {
        if found(&f) == expected && f.docs.save_as("none", "logs/z.c600log").is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(found(&f), expected);
    assert_eq!(f.answer(&export), answer, "the outcome stays what it was");
    drop((f, files, folders));
    std::fs::remove_dir_all(disk.root).unwrap();

    // The same where the folder does move, on every system.
    let files = MemFiles::new();
    let mut docs = alone(Moving(files.clone()));
    let answer = docs.export(LogFormat::Log, "x.c600log").expect("the file has its name");
    assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&files.get("x.c600log").unwrap()))));
    let moved = docs.with(|store| store.moved());
    let [moved] = moved.as_array().unwrap() else { panic!("{moved:?}") };
    assert_eq!(moved.get("file"), Some(&text("x.c600log")));
    assert_eq!(moved.get("code"), Some(&text(c600_session::code::DISK_FULL)));
    assert!(moved.get("message").and_then(Value::as_str).unwrap().contains("a folder that has been moved"));
}

/// A second save waits outside the store for at most the turn bound. It is refused as
/// busy, and the save that is under way ends.
#[test]
fn a_second_save_waits_only_for_the_turn_bound() {
    let (files, own) = (Gated::new(MemFiles::new()), Gated::new(MemFiles::new()));
    files.files.put("a.6cs", b"one");
    let mut store = store(&layer(), files.clone());
    store.set_session_files(Box::new(own.clone()));
    let mut docs = SharedDocuments::new(store);
    let a = id(&docs.open("a.6cs").unwrap());
    docs.with(|store| store.edit(&a, b"two")).unwrap();
    for (document, gate) in [(a.as_str(), &files.writing), (SESSION_DOCUMENT, &own.writing)] {
        for what in ["save", "save_as", "exit"] {
            if (what == "exit") != (document == SESSION_DOCUMENT) && what != "save" {
                continue;
            }
            let (mut saving, named) = (docs.clone(), document.to_owned());
            let first = gate.stop(move || saving.save(&named));
            let (mut busy, named) = (docs.clone(), document.to_owned());
            let answer = ends(move || match what {
                "save" => busy.save(&named),
                "save_as" => busy.save_as(&named, "b.6cs"),
                _ => busy.exit(),
            });
            let answer = answer.unwrap_or_else(|| panic!("{what} of {document} waits for a turn and holds the store"));
            assert_eq!(refusal(answer), code::LANE_FULL, "{what} of {document}");
            gate.go();
            first.join().unwrap().unwrap();
        }
    }
    docs.exit().unwrap();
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

/// Files whose writes go through, get their name, and are then found to have gone to a folder that has been moved.
#[derive(Clone)]
struct Moving(MemFiles);

impl Files for Moving {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.0.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        let file = place.name().to_owned();
        self.0.write_at(place, bytes, published)?;
        let detail = format!("`{file}` was written to a folder that has been moved");
        Err(Error::new(c600_session::code::DISK_FULL, detail))
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.0.create(place, bytes)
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
    // The file has its own bytes by now, though they may not last, and no other program's.
    docs.with(|store| store.edit(&a, b"four")).unwrap();
    assert!(docs.save(&a).unwrap_err().detail.contains("a folder that has been moved"));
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
    let mut store = store(&layer(), MemFiles::new());
    store.set_session_files(Box::new(held.clone()));
    let mut docs = SharedDocuments::new(store);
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
    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.files.write_at(place, bytes, published)
    }

    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        match *self.held.at() {
            At::Open => self.files.read(file),
            _ => Err(Error::new(code::ARGUMENT_FORM, format!("`{file}` does not read: access denied"))),
        }
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }
}

/// K2 A-01: while another program holds a file that changed, nothing is chosen about it, and what was known of it stands.
#[test]
fn a_file_that_does_not_read_is_neither_taken_nor_given_up() {
    let files = Held { files: MemFiles::new(), held: Gate::default() };
    files.files.put("a.6cs", b"one");
    let mut docs = alone(files.clone());
    let a = id(&docs.open("a.6cs").unwrap());
    docs.with(|store| store.edit(&a, b"two")).unwrap();
    files.files.put("a.6cs", b"another's");
    assert_eq!(refusal(docs.save(&a)), code::CONFIRMATION_REQUIRED);
    let (mark, sha256) = shown(&docs, &a);
    let place = field(&docs, &a, "place");
    files.held.set(At::Armed);
    assert!(docs.on_disk(&a).is_err());
    for version in [Version::Text, Version::File] {
        assert!(docs.choose(&mark, &sha256, version).is_err());
    }
    assert!(docs.save(&a).is_err() && docs.save_as(&a, "a.6cs").is_err());
    assert_eq!((field(&docs, &a, "contents"), field(&docs, &a, "place")), (text("two"), place));
    assert_eq!(files.files.get("a.6cs").as_deref(), Some(&b"another's"[..]));
    files.held.go();
    docs.choose(&mark, &sha256, Version::File).unwrap();
    assert_eq!(field(&docs, &a, "contents"), text("another's"));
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
    const LONG: Duration = Duration::from_secs(30);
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
    // The jobs of the layer until this one's answer is there, for `limit` at most.
    let answer = |layer: &mut CommandLayer<JournalStore>, started: &c600_command::Receipt, limit: Duration| {
        let until = Instant::now() + limit;
        while Instant::now() < until {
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
    let told = answer(&mut layer, &first, LONG).expect("the export is told while its thread is still at work");
    let stopped = files.written.wait(At::Stopped, true, Duration::from_secs(30));
    assert!(stopped, "the thread is past the publication and still at work");
    let bytes = files.files.get("a.c600log").unwrap();
    assert_eq!(told.get("file"), Some(&text("a.c600log")));
    assert_eq!(told.get("sha256"), Some(&text(&c600_digest::sha256_hex(&bytes))));
    let second = export(&mut layer, "b.c600log");
    // Well below the time after which a waiting export is refused as busy.
    assert_eq!(answer(&mut layer, &second, Duration::from_millis(200)), None, "one thread runs the jobs");
    files.written.go();
    let second = answer(&mut layer, &second, LONG).expect("the second export runs once the first thread has ended");
    assert_eq!(second.get("file"), Some(&text("b.c600log")));
}

#[test]
fn r4_01_preservation_skips_a_reserved_name() {
    let files = MemFiles::new();
    let mut docs = SharedDocuments::new(store(&layer(), files.clone()));
    let mut log = docs.session().unwrap();
    log.documents.push(c600_log::OpenDocument {
        identity: c600_log::DocumentIdentity::Untitled("unknown".into()),
        kind: "sketch".into(),
        contents: b"only copy".to_vec(),
        dirty: true,
        saved: None,
    });
    let bytes = c600_log::write(&log).unwrap();
    files.put(SESSION_FILE, &bytes);
    let dest = "session.unread-1.c600log";
    let reserved = docs.reserve(LogFormat::Log, dest).unwrap();
    docs.restore().unwrap();
    docs.export_reserved(&reserved).unwrap();
    assert!(files.get("session.unread-2.c600log") == Some(bytes));
}

#[test]
fn r4_01_checkpoint_skips_a_reserved_name() {
    let files = MemFiles::new();
    let mut docs = SharedDocuments::new(store(&layer(), files.clone()));
    let dest = "session.checkpoint-1.c600log";
    let reserved = docs.reserve(LogFormat::Log, dest).unwrap();
    let kept = docs.checkpoint().unwrap();
    let before = files.get(&kept).unwrap();
    script(&mut docs, b"new");
    docs.export_reserved(&reserved).unwrap();
    assert!(files.get(&kept) == Some(before));
    assert_eq!(kept, "session.checkpoint-2.c600log");
}

#[test]
fn r4_02_failed_lookup_cannot_give_away_the_log() {
    for export in [false, true] {
        let files = Gated::new(MemFiles::new());
        let places = Places::default();
        let mut first = session(files.files.clone(), &files.files, &places);
        script(&mut first, b"only copy");
        first.exit().unwrap();
        let before = files.files.get(SESSION_FILE).unwrap();
        let mut second = store(&layer(), files.clone());
        second.set_places(places);
        let job = files.lookup.stop(move || {
            if export {
                second.export(LogFormat::Log, SESSION_FILE)
            } else {
                second.save_as(SESSION_DOCUMENT, SESSION_FILE)
            }
        });
        drop(first);
        files.lookup.go();
        let result = job.join().unwrap();
        assert!(files.files.get(SESSION_FILE) == Some(before));
        assert_eq!(refusal(result), code::ARGUMENT_FORM);
    }
}

#[test]
fn r4_03_an_unowned_absence_is_never_cached() {
    let files = MemFiles::new();
    let places = Places::default();
    let open = || session(files.clone(), &files, &places);
    let mut first = open();
    let mut second = open();
    first.restore().unwrap();
    let observed = second.restore();
    let draft = script(&mut first, b"A");
    first.exit().unwrap();
    drop(first);
    second.exit().unwrap();
    drop(second);
    let third = open();
    third.restore().unwrap();
    assert_eq!(field(&third, &draft, "contents"), text("A"));
    assert!(observed.is_err());
}

#[test]
fn r4_04_reserved_exports_cannot_be_redirected() {
    let disk = Disk::new("binding");
    for fs in [false, true] {
        let mem = MemFiles::new();
        let open = || if fs { alone(FsFiles::new(&disk.root.join("logs")).unwrap()) } else { alone(mem.clone()) };
        let mut issuer = open();
        let mut other = open();
        let reserved = issuer.reserve(LogFormat::Log, "first.c600log").unwrap();
        assert!(other.export_reserved(&reserved).is_err());
        assert!(mem.get("first.c600log").is_none() && !disk.root.join("logs/first.c600log").exists());
        // There is no argument left with which to substitute a different destination or format.
        let answer = issuer.export_reserved(&reserved).unwrap();
        assert_eq!(answer.get("file"), Some(&text("first.c600log")));
        assert_eq!(answer.get("format"), Some(&text(LogFormat::Log.name())));
        let bytes = if fs { disk.get("logs/first.c600log") } else { mem.get("first.c600log").unwrap() };
        assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&bytes))));
        assert!(issuer.export_reserved(&reserved).is_err());
    }
    disk.end();
}

#[test]
fn r4_05_exit_rechecks_the_entire_inventory() {
    for close in [false, true] {
        let (files, own) = (MemFiles::new(), MemFiles::new());
        files.put("a.6cs", b"saved");
        let mut docs = session(files.clone(), &own, &Places::default());
        let a = id(&docs.open("a.6cs").unwrap());
        docs.with(|s| s.edit(&a, b"obsolete")).unwrap();
        let draft = script(&mut docs, b"survives");
        let (gate, mut exiting) = (Gate::default(), docs.clone());
        let point = gate.clone();
        let job = gate.stop(move || {
            stop_at(Point::Taken, &point);
            exiting.exit()
        });
        docs.with(|s| s.edit(&a, b"saved")).unwrap();
        if close {
            docs.close(&a, false).unwrap();
        }
        gate.go();
        let answer = job.join().unwrap().unwrap();
        let log = c600_log::read(&own.get(SESSION_FILE).unwrap()).unwrap();
        assert!(log.documents.iter().all(|d| d.contents != b"obsolete"));
        assert_eq!(log.documents.len(), if close { 1 } else { 2 });
        assert_eq!(answer.get("documents"), Some(&Value::Int(log.documents.len() as i64)));
        drop(docs);
        let next = session(files, &own, &Places::default());
        next.restore().unwrap();
        assert_eq!(next.with(|s| s.open_documents().len()), 1);
        assert_eq!(field(&next, &draft, "contents"), text("survives"));
    }
}

fn failed_exit(internal: bool) {
    let full = || Full { files: MemFiles::new(), full: Gate::default() };
    let (own, chosen) = (full(), full());
    let mut layer = layer();
    let mut store = store(&layer, chosen.clone());
    store.set_session_files(Box::new(own.clone()));
    let mut docs = SharedDocuments::new(store);
    layer.set_documents(Box::new(docs.clone()));
    docs.save_as(SESSION_DOCUMENT, "mine.c600log").unwrap();
    let old = chosen.files.get("mine.c600log").unwrap();
    script(&mut docs, b"only here");
    if internal {
        own.full.set(At::Armed);
    } else {
        chosen.full.set(At::Armed);
    }
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let receipt = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
    assert_eq!(layer.outcome(&receipt.command, &receipt.request).unwrap(), receipt);
    let Status::Refused(error) = receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!(error.code, c600_session::code::DISK_FULL);
    assert!(chosen.files.get("mine.c600log") == Some(old));
    if internal {
        assert!(own.files.get(SESSION_FILE).is_none());
    } else {
        let bytes = own.files.get(SESSION_FILE).unwrap();
        assert_eq!(c600_log::read(&bytes).unwrap().documents[0].contents, b"only here");
        assert!(
            error.detail.contains(SESSION_FILE)
                && error.detail.contains("mine.c600log")
                && error.detail.contains(&c600_digest::sha256_hex(&bytes)),
            "{}",
            error.detail
        );
    }
}

#[test]
fn r4_06_internal_failure_stops_exit() {
    failed_exit(true);
}
#[test]
fn r4_06_partial_exit_reports_both_files() {
    failed_exit(false);
}

#[test]
fn r4_07_retirement_reconciles_a_publication() {
    for point in [Point::Named, Point::Names] {
        let disk = Disk::new("retiring");
        let files = Checked { point, files: disk.folders.clone(), checks: Gate::default() };
        let mut f = Served::new(files.clone());
        files.checks.set(At::Armed);
        let export = f.export("logs/deep/x.c600log");
        f.layer.run_jobs();
        assert!(files.checks.wait(At::Stopped, true, Duration::from_secs(10)));
        f.layer.end_document_jobs();
        let at_end = f.outcome(&export);
        files.checks.go();
        for _ in 0..500 {
            f.layer.run_jobs();
            if matches!(f.outcome(&export), Status::Completed(_)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let answer = f.answer(&export);
        assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&disk.get("logs/deep/x.c600log")))));
        if point == Point::Named {
            assert!(matches!(at_end, Status::Completed(_)));
        }
        drop((files, f));
        disk.end();
    }
}

#[test]
fn r4_08_a_busy_worker_releases_the_next_destination() {
    let files = Gated::new(MemFiles::new());
    let mut f = Served::new(files.clone());
    files.written.set(At::Armed);
    let first = f.export("a.c600log");
    f.layer.run_jobs();
    assert!(files.written.wait(At::Stopped, true, Duration::from_secs(10)));
    assert!(matches!(f.finish(&first), Status::Completed(_)));
    let second = f.export("b.c600log");
    f.layer.run_jobs();
    std::thread::sleep(Duration::from_millis(2100));
    f.layer.run_jobs();
    let outcome = f.outcome(&second);
    let free = f.docs.reserve(LogFormat::Log, "b.c600log").is_ok();
    files.written.go();
    assert!(matches!(outcome,Status::Failed(ref error) if error.code == code::LANE_FULL), "{outcome:?}");
    assert!(free && f.layer.live_jobs().is_empty());
}

#[test]
fn r4_09_a_direct_save_does_not_hold_the_store() {
    let files = Gated::new(MemFiles::new());
    let mut docs = alone(files.clone());
    let id = script(&mut docs, b"draft");
    let mut saving = docs.clone();
    let job = files.writing.stop(move || saving.save_as(&id, "a.6cs"));
    let (tx, rx) = channel();
    let exit = std::thread::spawn(move || tx.send(docs.exit()));
    let result = rx.recv_timeout(Duration::from_secs(3));
    files.writing.go();
    job.join().unwrap().unwrap();
    exit.join().unwrap().unwrap();
    result.expect("exit blocked on an unrelated save").unwrap();
}

/// K2 SM-11, never: the record of a solve as a file takes the place of a file that is there without the solver's word, or a
/// stop, a failure or a kill leaves a part of it under the chosen name or a file of its own beside it.
#[test]
fn a_record_file_is_whole_or_not_there() {
    const FILE: &str = "logs/deep/x.json";
    let disk = Disk::new("record");
    let files = Checked { point: Point::Names, files: disk.folders.clone(), checks: Gate::default() };
    let mut f = Served::new(files.clone());
    let asked = |f: &mut Served| f.docs.clone().asking(|| f.record(FILE));
    let none = |disk: &Disk| disk.holds("logs/deep", &[]);

    // Stopped before it begins, it leaves nothing, and its place is free.
    let export = asked(&mut f);
    let Status::Running(job) = export.status else { panic!("{:?}", export.status) };
    f.shell.invoke(&mut f.layer, "job.stop", json::object([("job", Value::Int(job as i64))])).unwrap();
    f.layer.run_jobs();
    assert!(matches!(f.outcome(&export), Status::Cancelled(_)));
    none(&disk);

    // A file that came to be there after the admission stays, and then one that is there when the row asks.
    let export = asked(&mut f);
    disk.put(FILE, b"mine");
    let ended = f.finish(&export);
    assert!(matches!(&ended, Status::Failed(e) if e.code == code::CONFIRMATION_REQUIRED), "{ended:?}");
    let refused = asked(&mut f);
    assert!(matches!(&refused.status, Status::Refused(e) if e.code == code::CONFIRMATION_REQUIRED), "{refused:?}");
    assert!(f.layer.live_jobs().is_empty());
    assert_eq!(disk.get(FILE), b"mine");

    // The solver's word replaces it, whole and at once: until the new file has its name, the old one stands there. So it
    // does after a kill at this point.
    files.checks.set(At::Armed);
    let export = f.record(FILE);
    f.layer.run_jobs();
    assert!(files.checks.wait(At::Stopped, true, Duration::from_secs(30)), "the thread came to the name");
    assert_eq!(disk.get(FILE), b"mine");
    files.checks.go();
    assert!(matches!(f.finish(&export), Status::Completed(_)));
    let written = disk.get(FILE);
    let (answer, file) = (f.answer(&export), json::parse(&written).expect("a whole document"));
    assert_eq!(file.get("format"), Some(&text("c600-solve-record")));
    assert_eq!(
        (answer.get("file"), answer.get("format"), answer.get("texts")),
        (Some(&text(FILE)), Some(&text("solve-record")), Some(&Value::Int(0)))
    );
    assert_eq!(answer.get("sha256"), Some(&text(&c600_digest::sha256_hex(&written))));
    disk.holds("logs/deep", &["x.json"]);

    // The session's own log and a place outside the opened folders are no places for it, and nothing is made there.
    for place in [SESSION_FILE, "../x.json", "elsewhere/x.json"] {
        let refused = f.record(place);
        assert!(matches!(&refused.status, Status::Refused(_)), "{place}: {:?}", refused.status);
    }
    drop((files, f));

    // A write that fails leaves the file that was there, or none.
    let files = Gated::new(disk.folders.clone());
    let mut f = Served::new(files.clone());
    files.broken.set(At::Armed);
    let export = f.record(FILE);
    let ended = f.finish(&export);
    assert!(!matches!(ended, Status::Completed(_)), "{ended:?}");
    assert_eq!(disk.get(FILE), written);
    disk.holds("logs/deep", &["x.json"]);
    drop((files, f));
    disk.end();
}

/// A little more than the time that a job waits for another one's thread.
const PAST: Duration = Duration::from_millis(2100);

/// The rulings on the read of 6f44c51f, 1: a job that works has no limit, however long it takes; only one that waits for
/// another job's thread has. A session or an epoch that ends takes the worker's word: an export that writes has an unknown
/// outcome, which its late answer settles, and a check that still reads is cancelled.
#[test]
fn r8_1_only_a_wait_for_another_jobs_thread_has_a_limit() {
    for (slow, restart) in
        [(LOG_EXPORT_ROW, false), (LOG_EXPORT_ROW, true), (LOG_CHECK_ROW, false), (LOG_CHECK_ROW, true)]
    {
        let (what, export) = (format!("{slow}, restart: {restart}"), slow == LOG_EXPORT_ROW);
        let files = Gated::new(MemFiles::new());
        files.files.put("a.c600log", b"no log");
        let mut f = Served::new(files.clone());
        let gate = if export { &files.writing } else { &files.reading };
        gate.set(At::Armed);
        let first = f.job(slow, "a.c600log");
        f.layer.run_jobs();
        assert!(gate.wait(At::Stopped, true, Duration::from_secs(10)), "{what}");
        f.layer.run_jobs();
        std::thread::sleep(PAST);
        f.layer.run_jobs();
        assert!(matches!(f.outcome(&first), Status::Running(_)), "{what}: {:?}", f.outcome(&first));
        assert_eq!(f.layer.live_jobs().len(), 1, "{what}");

        match restart {
            true => f.layer.restart(Secret::fixed(SECRET)),
            false => f.layer.end_document_jobs(),
        }
        let ended = if export { Status::UnknownOutcome } else { Status::Cancelled(CancelReason::ByUser) };
        assert_eq!(f.outcome(&first), ended, "{what}");

        // A second job waits for the thread, and no longer than its limit.
        let second = f.export("b.c600log");
        f.layer.run_jobs();
        assert!(matches!(f.outcome(&second), Status::Running(_)), "{what}: {:?}", f.outcome(&second));
        std::thread::sleep(PAST);
        f.layer.run_jobs();
        let refused = f.outcome(&second);
        assert!(matches!(&refused, Status::Failed(e) if e.code == code::LANE_FULL), "{what}: {refused:?}");
        assert_eq!(f.outcome(&first), ended, "{what}");
        let third = f.export("b.c600log");
        gate.go();
        assert!(matches!(f.finish(&third), Status::Completed(_)), "{what}");
        if export {
            let sha256 = text(&c600_digest::sha256_hex(&files.files.get("a.c600log").unwrap()));
            assert_eq!(f.answer(&first).get("sha256"), Some(&sha256), "its late answer settles it");
        } else {
            assert_eq!(f.outcome(&first), ended, "{what}");
        }
    }
}

/// A check and an export that take longer than that complete with their answers.
#[test]
fn r8_1_a_slow_job_completes() {
    for slow in [LOG_EXPORT_ROW, LOG_CHECK_ROW] {
        let files = Gated::new(MemFiles::new());
        files.files.put("a.c600log", b"no log");
        let mut f = Served::new(files.clone());
        let gate = if slow == LOG_EXPORT_ROW { &files.writing } else { &files.reading };
        gate.set(At::Armed);
        let job = f.job(slow, "a.c600log");
        for _ in 0..3 {
            f.layer.run_jobs();
            std::thread::sleep(PAST / 2);
        }
        gate.go();
        let status = f.finish(&job);
        assert!(matches!(status, Status::Completed(_)), "{slow}: {status:?}");
        assert_eq!(f.answer(&job).get("file"), Some(&text("a.c600log")));
    }
}

/// Ruling 2: a receipt whose late answer is awaited is kept through every restart, and settles when the answer comes, also
/// when the thread broke. Then it goes with the next restart like any other.
#[test]
fn r8_2_a_late_answer_settles_after_any_number_of_restarts() {
    for broken in [false, true] {
        let files = Gated::new(MemFiles::new());
        let mut f = Served::new(files.clone());
        files.writing.set(At::Armed);
        let export = f.export("a.c600log");
        f.layer.run_jobs();
        assert!(files.writing.wait(At::Stopped, true, Duration::from_secs(10)));
        for restart in 1..4 {
            f.layer.restart(Secret::fixed(SECRET));
            f.layer.run_jobs();
            assert_eq!(f.outcome(&export), Status::UnknownOutcome, "restart {restart}");
        }
        if broken {
            files.broken.set(At::Armed);
        }
        files.writing.go();
        for _ in 0..2500 {
            f.layer.run_jobs();
            if f.outcome(&export) != Status::UnknownOutcome {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        match f.outcome(&export) {
            Status::Completed(_) if !broken => _ = f.answer(&export),
            Status::Failed(e) if broken => assert_eq!(e.code, code::ENGINE_LOST),
            other => panic!("broken: {broken}: {other:?}"),
        }
        files.broken.go();
        let next = f.export("a.c600log");
        assert!(matches!(f.finish(&next), Status::Completed(_)), "its file and the thread are free");
        f.layer.restart(Secret::fixed(SECRET));
        assert_eq!(f.outcome(&export), Status::UnknownOutcome, "it goes like any other");
    }
}

/// Ruling 3: the file of an export is free before the export is told as completed, so that whoever saw the answer opens it.
#[test]
fn r8_3_a_file_is_free_before_its_export_is_told() {
    let disk = Disk::new("free");
    let files = Checked { point: Point::Told, files: disk.folders.clone(), checks: Gate::default() };
    let mut f = Served::new(files.clone());
    files.checks.set(At::Armed);
    let export = f.export("logs/deep/x.c600log");
    f.layer.run_jobs();
    assert!(files.checks.wait(At::Stopped, true, Duration::from_secs(10)), "the thread is at the telling");
    let told = f.finish(&export);
    let opened = f.docs.open("deep/x.c600log");
    files.checks.go();
    assert!(matches!(told, Status::Completed(_)), "{told:?}");
    opened.expect("the file is free");
    drop((f, files));
    disk.end();

    let files = Gated::new(MemFiles::new());
    let mut f = Served::new(files.clone());
    files.written.set(At::Armed);
    let export = f.export("x.c600log");
    f.layer.run_jobs();
    assert!(files.written.wait(At::Stopped, true, Duration::from_secs(10)));
    let told = f.finish(&export);
    let opened = f.docs.open("x.c600log");
    files.written.go();
    assert!(matches!(told, Status::Completed(_)), "{told:?}");
    opened.expect("the file is free");
}

/// Files whose folder does not sync while the gate is armed.
#[derive(Clone)]
struct Unsynced<F> {
    files: F,
    fails: Gate,
}

impl<F: Files> Files for Unsynced<F> {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.files.read(file)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.files.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.files.exists(file)
    }

    fn existing(&self, file: &str) -> Result<Option<FilePlace>, Error> {
        self.files.existing(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        self.files.place(file, make)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        let fails = self.fails.clone();
        on_points(Some(Box::new(move |at| at != Point::Syncs || *fails.at() == At::Open)));
        let written = self.files.write_at(place, bytes, published);
        on_points(None);
        written
    }
}

/// Ruling 4: nothing is told as saved before its folder is synced. When that fails, the failure says that the file is there,
/// and the document stays unsaved.
#[test]
fn r8_4_nothing_is_told_as_saved_before_its_folder_is_synced() {
    let disk = Disk::new("synced");
    let fails = Gate::default();
    let files = Unsynced { files: disk.folders.clone(), fails: fails.clone() };
    let saves = FsFiles::inside(&disk.root.join("session"), "saves").unwrap();
    let mut f = Served::over(files.clone(), Unsynced { files: saves, fails: fails.clone() });
    let there = |answer: Result<Value, Error>, what: &str| {
        let error = answer.expect_err(what);
        assert_eq!(error.code, c600_session::code::DISK_FULL, "{what}");
        assert!(error.detail.contains("is there"), "{what}: {}", error.detail);
    };
    let a = script(&mut f.docs, b"one");
    fails.set(At::Armed);
    there(f.docs.save_as(&a, "logs/a.6cs"), "a save as");
    assert_eq!(disk.get("logs/a.6cs"), b"one");
    assert_eq!((field(&f.docs, &a, "dirty"), field(&f.docs, &a, "file")), (Value::Bool(true), Value::Null));
    fails.go();
    f.docs.save_as(&a, "logs/a.6cs").unwrap();
    f.docs.with(|store| store.edit(&a, b"two")).unwrap();
    fails.set(At::Armed);
    there(f.docs.save(&a), "a save");
    assert_eq!(disk.get("logs/a.6cs"), b"two");
    assert_eq!(field(&f.docs, &a, "dirty"), Value::Bool(true), "a power cut may still take it");

    // An export is no success, and its failure is its outcome and nothing that is found later.
    there(f.docs.export(LogFormat::Log, "logs/e.c600log"), "an export");
    let job = f.export("logs/j.c600log");
    let Status::Failed(error) = f.finish(&job) else { panic!("{:?}", f.outcome(&job)) };
    there(Err(error), "an export's job");
    assert!(!disk.get("logs/e.c600log").is_empty() && !disk.get("logs/j.c600log").is_empty());
    assert_eq!(f.docs.with(|store| store.moved()), Value::Array(Vec::new()));

    // The session's own log holds a draft now, so the end of the session takes it out again.
    there(f.docs.save(SESSION_DOCUMENT), "a save of the session");
    there(f.docs.exit(), "an exit");
    fails.go();
    f.docs.close(&a, true).unwrap();
    f.docs.forget().unwrap();
    let log = c600_log::read(&disk.get("session/saves/session.c600log")).unwrap();
    assert!(log.documents.is_empty(), "a discarded text does not come back");
    fails.set(At::Armed);
    there(f.docs.save_as(SESSION_DOCUMENT, "logs/s.c600log"), "a save as of the session");
    fails.go();
    f.docs.exit().unwrap();
    drop((f, files));
    disk.end();
}

/// A network share has no barrier for a folder. The file itself is synced there, so what is written there is saved. The
/// share is this computer's own, which only an administrator can open; without it the test says so and ends.
#[cfg(windows)]
#[test]
fn a_share_without_a_folder_barrier_still_saves() {
    let disk = Disk::new("share");
    std::fs::create_dir_all(disk.root.join("logs")).unwrap();
    let root = disk.root.to_str().unwrap().trim_start_matches(r"\\?\").to_owned();
    let (drive, rest) = root.split_once(':').unwrap();
    let share = std::path::PathBuf::from(format!(r"\\localhost\{drive}${rest}\logs"));
    match c600_platform::sync_directory(&share) {
        Err(error) if c600_platform::no_directory_barrier(&error) => {}
        other => return eprintln!("no share without a barrier here, so nothing was tried: {other:?}"),
    }
    let mut docs = alone(FsFiles::new(&share).unwrap());
    let new = id(&docs.create(DocumentKind::Script).unwrap());
    docs.with(|store| store.edit(&new, b"one")).unwrap();
    docs.save_as(&new, "a.6cs").unwrap();
    assert_eq!(field(&docs, &new, "dirty"), Value::Bool(false));
    docs.with(|store| store.edit(&new, b"two")).unwrap();
    docs.save(&new).unwrap();
    assert_eq!((disk.get("logs/a.6cs"), field(&docs, &new, "dirty")), (b"two".to_vec(), Value::Bool(false)));
    drop(docs);
    disk.end();
}

/// Ruling 7: a file has one spelling. An empty part, `.`, `..`, a separator at the end and a backslash are refused as any
/// wrong name is, and nothing is made on the way.
#[test]
fn r8_7_a_file_has_one_spelling() {
    let disk = Disk::new("spelled");
    disk.put("logs/deep/a.c600log", b"no log");
    let mut docs = alone(disk.folders.clone());
    let new = id(&docs.create(DocumentKind::Log).unwrap());
    let own = FsFiles::new(&disk.root.join("logs")).unwrap();
    for name in [
        "/deep/a.c600log",
        "deep//a.c600log",
        "./deep/a.c600log",
        "deep/./a.c600log",
        "deep/../deep/a.c600log",
        "../logs/deep/a.c600log",
        "deep/a.c600log/",
        "deep/a.c600log/.",
        "deep\\a.c600log",
        "/new/a.c600log",
        "new//a.c600log",
    ] {
        // The session's own files have the same door.
        let error = own.read(name).unwrap_err();
        assert!(error.detail.contains("is not a relative file name"), "{name}: {}", error.detail);
        let name = format!("logs/{name}");
        assert_eq!(refusal(disk.folders.read(&name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(disk.folders.exists(&name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(disk.folders.place(&name, true).map(|_| ())), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(docs.open(&name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(docs.check(&name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(docs.save_as(&new, &name)), code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal(docs.export(LogFormat::Log, &name)), code::ARGUMENT_FORM, "{name}");
    }
    disk.holds("logs", &["deep"]);
    disk.holds("logs/deep", &["a.c600log"]);
    docs.open("logs/deep/a.c600log").unwrap();
    drop((docs, own));
    disk.end();
}

/// Ruling 8: whether the session's log holds a draft is known from the log that is written. A document that is made while the
/// session is saved is in the log or not, and once it was discarded it is out of the log in either case. The two threads
/// meet at a new distance each time.
#[test]
fn r8_8_a_draft_in_the_log_is_known_to_be_there() {
    const TIMES: u32 = 4000;
    let own = MemFiles::new();
    let docs = session(MemFiles::new(), &own, &Places::default());
    let meet = Arc::new(std::sync::Barrier::new(2));
    let (mut editing, met) = (docs.clone(), Arc::clone(&meet));
    let editor = std::thread::spawn(move || {
        for time in 0..TIMES {
            met.wait();
            for _ in 0..time % 400 {
                std::hint::spin_loop();
            }
            let made = id(&editing.create(DocumentKind::Script).unwrap());
            met.wait();
            editing.close(&made, true).unwrap();
            met.wait();
        }
    });
    let mut saving = docs.clone();
    let mut back = 0;
    for _ in 0..TIMES {
        meet.wait();
        saving.save(SESSION_DOCUMENT).unwrap();
        meet.wait();
        meet.wait();
        docs.forget().unwrap();
        back += c600_log::read(&own.get(SESSION_FILE).unwrap()).unwrap().documents.len();
    }
    editor.join().unwrap();
    assert_eq!(back, 0, "discarded documents would come back");
}
