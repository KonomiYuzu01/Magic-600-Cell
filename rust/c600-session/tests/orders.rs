//! K2 P3: the orders of the steps. For one file and one document every pair of operations runs in every order of their
//! steps, and every operation runs with every two others in a row in its gaps. The steps are driven one by one, at the
//! points that the document service passes ([`Point`]), so a run is the same each time and waits for no clock.
//!
//! Two statements hold in every run:
//!
//! 1. No acknowledged text is replaced by an older one. Once the solver was told that a text is in a file, only an operation
//!    that was admitted after that answer changes the file, or one that waited for its turn meanwhile and then took a later
//!    text of the same document, or of the live session.
//! 2. No text is lost. The last text of a document is in the document, in a file that the solver was told holds it, or in
//!    the session's log, from which it comes back. No operation here discards one.

mod common;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::{
    digest, CommandLayer, Direction, DocumentKind, Documents, Receipt, Secret, Shell, Status, Table,
    DOCUMENT_CLOSE_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW, LOG_EXPORT_ROW,
    SESSION_DOCUMENT, WHOLE_SESSION,
};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::MemDisk;
use c600_session::documents::{on_points, DocumentStore, MemFiles, Places, Point, SharedDocuments};
use c600_session::JournalStore;

/// The one file, another one, and the session's own log.
const FILE: &str = "x.c600log";
const OTHER: &str = "y.c600log";
const LOG: &str = "session.c600log";
/// What the file holds at first.
const FIRST: &[u8] = b"first";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Edit,
    /// The edit that types the file's first text again.
    Revert,
    Save,
    SaveAsSame,
    SaveAsOther,
    /// The Save As of the live session to the same file.
    SaveSession,
    ExportSame,
    Stop,
    Undo,
    Close,
    Open,
    /// The exit, and the next opening of the session.
    ExitAndResume,
}

const OPS: [Op; 12] = [
    Op::Edit,
    Op::Revert,
    Op::Save,
    Op::SaveAsSame,
    Op::SaveAsOther,
    Op::SaveSession,
    Op::ExportSame,
    Op::Stop,
    Op::Undo,
    Op::Close,
    Op::Open,
    Op::ExitAndResume,
];

/// What the document is at first.
#[derive(Clone, Copy, Debug)]
enum Start {
    /// It has a text and no file, and the file is there.
    Untitled,
    /// It was opened from the file.
    Opened,
    /// It was opened from the file and edited.
    Edited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Text(u64, i64),
    Session(u64),
}

#[derive(Clone, Copy, Debug)]
struct Taken {
    owner: Owner,
    revision: (u64, u64),
}

fn later(waited: bool, old: Option<Taken>, new: Option<Taken>) -> bool {
    let (Some(old), Some(new)) = (old, new) else { return false };
    waited && old.owner == new.owner && new.revision > old.revision
}

/// The two callers must be able to enter the service concurrently. Each uses a real shell and
/// command layer. Both install the same store, whose live history comes from the journal below.
struct Driver {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    idle: SharedDocuments,
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

impl Driver {
    fn new() -> Self {
        let journal = JournalStore::create(Box::new(MemDisk::new())).unwrap();
        let k = common::kernel();
        let layer = CommandLayer::new(
            k.clone(),
            Table::h08(),
            Secret::fixed([7; 32]),
            journal,
            "s1",
            k.solved(),
            ProtectedSet::none(),
        );
        let idle = SharedDocuments::new(DocumentStore::new(
            k,
            layer.table().clone(),
            layer.store().history_reader(),
            Box::new(MemFiles::new()),
            LOG,
        ));
        Self { layer, shell: Shell::new(Secret::fixed([7; 32]), "walk"), idle }
    }

    fn seed_move(&mut self) {
        let word = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
        let r = self.press("operation.preview", c600_command::draft_args(&word));
        let Status::Running(job) = r.status else { panic!("{r:?}") };
        self.layer.run_jobs();
        c600_command::HeadlessFrames::new().present(&mut self.shell, &mut self.layer, job).unwrap();
        let r = self.press("operation.execute", json::object([("preview", Value::Int(job as i64))]));
        assert!(matches!(r.status, Status::Committed(_)));
        assert!(self.layer.undo_hint(Direction::Undo).is_some());
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn detach(&mut self) {
        self.layer.set_documents(Box::new(self.idle.clone()));
    }

    fn result(&self, r: &Receipt) -> Option<Value> {
        let receipt = self.layer.outcome(&r.command, &r.request).unwrap();
        assert_eq!(receipt.job, r.job);
        let Status::Completed(done) = receipt.status else {
            assert!(matches!(receipt.status, Status::Refused(_) | Status::Cancelled(_)), "{receipt:?}");
            return None;
        };
        let result = done.result.unwrap();
        assert_eq!(result.job, r.job);
        let value = self.layer.document_result(&result.digest).unwrap();
        assert_eq!(digest(value), result.digest);
        Some(value.clone())
    }
}

struct Rig {
    history: Mutex<Driver>,
    callers: [Mutex<Driver>; 2],
}

impl Rig {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            history: Mutex::new(Driver::new()),
            callers: std::array::from_fn(|_| Mutex::new(Driver::new())),
        })
    }
}

/// What the solver was told is in a file, and when.
struct Told {
    bytes: Vec<u8>,
    taken: Option<Taken>,
    at: u64,
}

/// The last text of a document that was closed, or whose session ended.
struct Left {
    bytes: Vec<u8>,
    at: u64,
    /// The files that held it then, as the solver was told.
    files: Vec<&'static str>,
    /// It came back, or an operation after the close replaced it in its file.
    done: bool,
}

/// The operation that a side is at.
#[derive(Default)]
struct Running {
    admitted: u64,
    waited: bool,
    owner: Option<Owner>,
    taken: Option<Taken>,
    store: Option<SharedDocuments>,
    export: Option<Receipt>,
    published: Option<Vec<u8>>,
    snapshot: Option<Vec<u8>>,
}

struct World {
    now: u64,
    rig: Arc<Rig>,
    files: MemFiles,
    own: MemFiles,
    places: Places,
    /// The open session, and how many there were before it.
    docs: Option<SharedDocuments>,
    session: u64,
    /// The document that the operations are about: its id and the number of its opening.
    document: Option<(String, i64)>,
    /// The last text of each open document of the open session, by the number of its opening, and the text's own number.
    texts: BTreeMap<i64, (Vec<u8>, u64)>,
    count: u64,
    told: BTreeMap<&'static str, Told>,
    left: Vec<Left>,
    running: [Running; 2],
    seen: BTreeMap<&'static str, Option<Vec<u8>>>,
    pending: Option<Vec<(String, Vec<u8>)>>,
    broken: Vec<&'static str>,
}

fn drafts(docs: &SharedDocuments) -> Vec<(String, Vec<u8>)> {
    docs.with(|s| {
        s.open_documents()
            .into_iter()
            .filter_map(|id| {
                let d = s.document(id).unwrap();
                (d.get("dirty") == Some(&Value::Bool(true))).then(|| {
                    let file = d.get("file").and_then(Value::as_str).unwrap_or(id);
                    (file.to_owned(), name(&d, "contents").into_bytes())
                })
            })
            .collect()
    })
}

fn number(answer: &Value) -> i64 {
    answer.get("number").and_then(Value::as_i64).unwrap_or(-1)
}

fn name(answer: &Value, field: &str) -> String {
    answer.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

impl World {
    fn new(rig: Arc<Rig>, start: Start) -> World {
        let mut world = World {
            now: 1,
            rig,
            files: MemFiles::new(),
            own: MemFiles::new(),
            places: Places::default(),
            docs: None,
            session: 0,
            document: None,
            texts: BTreeMap::new(),
            count: 0,
            told: BTreeMap::new(),
            left: Vec::new(),
            running: std::array::from_fn(|_| Running::default()),
            seen: BTreeMap::new(),
            pending: None,
            broken: Vec::new(),
        };
        world.files.put(FILE, FIRST);
        world.seen.insert(FILE, Some(FIRST.to_vec()));
        world.open_session();
        let mut docs = world.docs();
        let made = match start {
            Start::Untitled => docs.create(DocumentKind::Log),
            _ => docs.open(FILE),
        }
        .unwrap();
        let (id, number) = (name(&made, "document"), number(&made));
        world.document = Some((id.clone(), number));
        world.text(number, FIRST);
        match start {
            Start::Opened => {}
            _ => {
                docs.with(|store| store.edit(&id, b"draft")).unwrap();
                world.text(number, b"draft");
            }
        }
        if !matches!(start, Start::Untitled) {
            world.told.insert(
                FILE,
                Told {
                    bytes: FIRST.to_vec(),
                    taken: Some(Taken { owner: Owner::Text(0, number), revision: (1, 0) }),
                    at: 0,
                },
            );
        }
        world
    }

    fn docs(&self) -> SharedDocuments {
        self.docs.clone().expect("a session is open")
    }

    /// Opens the session, new or again, over the same files.
    fn open_session(&mut self) {
        let driver = self.rig.history.lock().unwrap();
        let layer = &driver.layer;
        let (history, table) = (layer.store().history_reader(), layer.table().clone());
        let mut store = DocumentStore::new(common::kernel(), table, history, Box::new(self.files.clone()), LOG);
        store.set_session_files(Box::new(self.own.clone()));
        store.set_places(self.places.clone());
        self.docs = Some(SharedDocuments::new(store));
    }

    /// The document that the operations are about, while it is open.
    fn document(&self) -> Option<(String, i64)> {
        self.document.clone()
    }

    fn text(&mut self, opening: i64, bytes: &[u8]) {
        self.count += 1;
        self.texts.insert(opening, (bytes.to_vec(), self.count));
    }

    fn holds(&self, file: &str, bytes: &[u8]) -> bool {
        let told = self.told.get(file).is_some_and(|told| told.bytes == bytes);
        told && self.files.get(file).as_deref() == Some(bytes)
    }

    /// Statement 1, for what `side` did to the files since the last look.
    fn look(&mut self, side: usize) {
        let by = &self.running[side];
        for file in [FILE, OTHER, LOG] {
            let bytes = if file == LOG { self.own.get(file) } else { self.files.get(file) };
            if self.seen.get(file) == Some(&bytes) || (bytes.is_none() && !self.seen.contains_key(file)) {
                continue;
            }
            if file == LOG && (bytes.is_none() || by.snapshot != bytes) {
                self.broken.push("the internal log differs from the captured inventory");
            }
            if let Some(told) = self.told.get(file).filter(|told| by.admitted <= told.at) {
                if !later(by.waited, told.taken, by.taken) {
                    self.broken.push("an acknowledged text is replaced by an older one");
                }
            }
            for left in self.left.iter_mut().filter(|left| by.admitted > left.at && left.files.contains(&file)) {
                left.done = true;
            }
            self.seen.insert(file, bytes);
        }
    }

    fn tell(&mut self, side: usize, file: &str, hash: &str) {
        self.look(side);
        let file = match file {
            FILE => FILE,
            OTHER => OTHER,
            LOG => LOG,
            _ => panic!("unknown receipt file {file}"),
        };
        let bytes = if file == LOG { self.own.get(file) } else { self.files.get(file) };
        let by = &self.running[side];
        let Some(bytes) = bytes else {
            self.broken.push("the receipt names an absent file");
            return;
        };
        if by.published.as_ref().is_some_and(|p| p != &bytes) {
            self.broken.push("the export changed between publication and its receipt");
        }
        if c600_digest::sha256_hex(&bytes) != hash || by.snapshot.as_ref().is_some_and(|s| s != &bytes) {
            self.broken.push("the solver was told of a text that the file does not hold");
        }
        self.told.insert(file, Told { bytes, taken: by.taken, at: self.now });
    }

    fn export_result(&mut self, side: usize, answer: Option<Value>) {
        match answer {
            Some(value) => {
                assert_eq!(name(&value, "file"), FILE);
                assert_eq!(name(&value, "format"), "c600log");
                self.tell(side, FILE, &name(&value, "sha256"));
            }
            None if self.running[side].published.is_some() => self.broken.push("a cancelled export published"),
            None => {}
        }
    }

    fn restored(&mut self, expected: &[(String, Vec<u8>)], restored: bool) {
        let got: Vec<_> = self.open().into_iter().map(|(_, id, bytes)| (id, bytes)).collect();
        if !restored || got != expected {
            self.broken.push("the first restore did not return exactly the drafts");
        }
        self.came_back();
    }

    /// The document of the opening `opening` is not open any more.
    fn leave(&mut self, opening: i64) {
        let Some((bytes, _)) = self.texts.remove(&opening) else { return };
        let files = [FILE, OTHER].into_iter().filter(|file| self.holds(file, &bytes)).collect();
        self.left.push(Left { bytes, at: self.now, files, done: false });
    }

    /// The documents of the open session, by the numbers of their openings, with their ids and texts.
    fn open(&self) -> Vec<(i64, String, Vec<u8>)> {
        self.docs().with(|store| {
            let ids = store.open_documents().into_iter().map(str::to_owned).collect::<Vec<_>>();
            let open = |id: String| {
                let document = store.document(&id).unwrap();
                (number(&document), id, name(&document, "contents").into_bytes())
            };
            ids.into_iter().map(open).collect()
        })
    }

    /// The documents that came back are the solver's again.
    fn came_back(&mut self) {
        for (opening, id, bytes) in self.open() {
            if self.texts.contains_key(&opening) {
                continue;
            }
            self.text(opening, &bytes);
            for left in self.left.iter_mut().filter(|left| left.bytes == bytes) {
                left.done = true;
            }
            self.document.get_or_insert((id, opening));
        }
    }

    /// Statement 2, once every operation is over.
    fn end(&mut self) {
        let open = self.open();
        let kept = |bytes: &[u8]| open.iter().any(|(_, _, text)| text == bytes);
        // What the session's log keeps is open by now, since the session looked at it last.
        let safe = |bytes: &[u8]| kept(bytes) || [FILE, OTHER].iter().any(|f| self.holds(f, bytes));
        let last = |(opening, (bytes, _)): (&i64, &(Vec<u8>, u64))| {
            open.iter().any(|(number, _, text)| number == opening && text == bytes)
        };
        if !self.texts.iter().all(last) || !self.left.iter().filter(|left| !left.done).all(|left| safe(&left.bytes)) {
            self.broken.push("a text is lost");
        }
        if self.docs().with(|store| store.drafts()).get("unread") != Some(&Value::Null) {
            self.broken.push("the session's log does not come back");
        }
    }
}

type Held = Arc<Mutex<World>>;

fn held(world: &Held) -> MutexGuard<'_, World> {
    world.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a side stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    /// Before its next operation, or before a job that was admitted runs.
    Begin,
    Point(Point),
    Over,
}

/// One side's operations, and whether each of them runs whole, without a stop at its points.
#[derive(Clone)]
struct Task {
    ops: Vec<Op>,
    whole: bool,
}

/// A side of a run on its own thread, which goes to its next point each time it is told to.
struct Side {
    tasks: Sender<(Task, Held)>,
    go: Sender<bool>,
    at: Receiver<At>,
}

struct Steps {
    me: usize,
    world: RefCell<Option<Held>>,
    go: Receiver<bool>,
    at: Sender<At>,
    whole: Cell<bool>,
    /// While the session is opened again nothing stops, and nothing waits.
    quiet: Cell<bool>,
}

impl Steps {
    fn stop(&self, at: At) -> bool {
        self.at.send(at).expect("the walk goes on");
        self.go.recv().expect("the walk goes on")
    }

    fn pass(&self, point: Point) -> bool {
        if self.quiet.get() {
            return false;
        }
        let world = self.world.borrow().clone();
        if let Some(world) = world {
            let mut world = held(&world);
            if matches!(point, Point::Named | Point::Told) {
                world.look(self.me);
            }
            let bytes = (point == Point::Told).then(|| world.files.get(FILE)).flatten();
            let rig = world.rig.clone();
            let by = &mut world.running[self.me];
            match point {
                Point::Waits => by.waited = true,
                Point::Taken => {
                    let docs = by.store.as_ref().unwrap();
                    if let Some(owner) = by.owner {
                        let revision = match owner {
                            Owner::Text(_, opening) => docs.with(|s| {
                                let mark = s
                                    .open_documents()
                                    .into_iter()
                                    .filter_map(|id| s.mark(id))
                                    .find(|m| number(m) == opening)
                                    .unwrap();
                                (mark.get("edit").and_then(Value::as_i64).unwrap() as u64, 0)
                            }),
                            Owner::Session(_) => {
                                let history = rig.history.lock().unwrap().layer.revision().state;
                                (docs.with(|s| s.inventory()), history)
                            }
                        };
                        by.taken = Some(Taken { owner, revision });
                    }
                    if !matches!(by.owner, Some(Owner::Text(_, _))) && by.snapshot.is_some() {
                        by.snapshot = Some(c600_log::write(&docs.session().unwrap()).unwrap());
                    }
                }
                Point::Told => by.published = bytes,
                _ => {}
            }
        }
        // A synchronous command returns its receipt in this same turn once publication is complete.
        if matches!(point, Point::Told | Point::Named) {
            return true;
        }
        (self.whole.get() && point != Point::Waits) || self.stop(At::Point(point))
    }

    fn run(&self, op: Op, world: &Held) {
        let me = self.me;
        let (docs, document, session, rig) = {
            let mut w = held(world);
            let docs = w.docs();
            let document = w.document();
            let owner = match op {
                Op::Save | Op::SaveAsSame | Op::SaveAsOther => {
                    document.as_ref().map(|(_, n)| Owner::Text(w.session, *n))
                }
                Op::SaveSession | Op::ExitAndResume => Some(Owner::Session(w.session)),
                _ => None,
            };
            let snapshot = matches!(op, Op::SaveSession | Op::ExitAndResume | Op::ExportSame).then(Vec::new);
            w.running[me] =
                Running { admitted: w.now, owner, store: Some(docs.clone()), snapshot, ..Running::default() };
            (docs, document, w.session, w.rig.clone())
        };
        let other = 1 - me;
        let finish = |retire: bool| {
            let Some(started) = held(world).running[other].export.clone() else { return };
            let Ok(mut caller) = rig.callers[other].try_lock() else { return };
            if retire {
                caller.layer.end_document_jobs();
            } else {
                let job = started.job.unwrap();
                let stop = caller.press("job.stop", json::object([("job", Value::Int(job as i64))]));
                assert!(matches!(stop.status, Status::Completed(_) | Status::Refused(_)));
            }
            let outcome = caller.layer.outcome(&started.command, &started.request).unwrap();
            assert!(matches!(outcome.status, Status::Cancelled(_)));
            caller.detach();
        };
        let command = |row, args| {
            let mut caller = rig.callers[me].lock().unwrap();
            caller.layer.set_documents(Box::new(docs.clone()));
            let receipt = caller.press(row, args);
            let result = caller.result(&receipt);
            caller.detach();
            result
        };
        let saved = |answer: Option<Value>| {
            if let Some(answer) = answer {
                held(world).tell(me, &name(&answer, "file"), &name(&answer, "sha256"));
            }
        };
        let save_as = |id: &str, file: &str| {
            saved(command(DOCUMENT_SAVE_AS_ROW, json::object([("document", text(id)), ("destination", text(file))])));
        };
        match (op, document) {
            (Op::Edit | Op::Revert, Some((id, opening))) => {
                let mut world = held(world);
                let edited = format!("text {}", world.count + 1).into_bytes();
                let bytes = if op == Op::Edit { edited } else { FIRST.to_vec() };
                docs.with(|store| store.edit(&id, &bytes)).unwrap();
                world.text(opening, &bytes);
            }
            (Op::Save, Some((id, _))) => saved(command(DOCUMENT_SAVE_ROW, json::object([("document", text(&id))]))),
            (Op::SaveAsSame, Some((id, _))) => save_as(&id, FILE),
            (Op::SaveAsOther, Some((id, _))) => save_as(&id, OTHER),
            (Op::SaveSession, _) => save_as(SESSION_DOCUMENT, FILE),
            (Op::ExportSame, _) => {
                let started = {
                    let mut caller = rig.callers[me].lock().unwrap();
                    caller.layer.set_documents(Box::new(docs.clone()));
                    let receipt = caller.press(
                        LOG_EXPORT_ROW,
                        json::object([
                            ("destination", text(FILE)),
                            ("history", text(WHOLE_SESSION)),
                            ("format", text("c600log")),
                        ]),
                    );
                    if !matches!(receipt.status, Status::Running(_)) {
                        assert!(matches!(receipt.status, Status::Refused(_)));
                        caller.detach();
                        return;
                    }
                    receipt
                };
                held(world).running[me].export = Some(started.clone());
                if !self.whole.get() {
                    self.stop(At::Begin);
                }
                let mut caller = rig.callers[me].lock().unwrap();
                caller.layer.run_jobs();
                let answer = caller.result(&started);
                caller.layer.end_document_jobs();
                assert!(caller.layer.live_jobs().is_empty());
                caller.detach();
                held(world).export_result(me, answer);
            }
            (Op::Stop, _) => finish(false),
            (Op::Undo, _) => {
                let mut driver = rig.history.lock().unwrap();
                let hint = driver.layer.undo_hint(Direction::Undo);
                let target = hint.unwrap_or(c600_command::ActionHint { order: 1, target: 1 });
                let undo = driver.press("session.undo", json::object([("hint", target.to_json())]));
                match hint {
                    Some(_) => assert!(matches!(undo.status, Status::Committed(_))),
                    None => assert!(matches!(undo.status, Status::Refused(_))),
                }
            }
            (Op::Close, Some((id, opening))) => {
                if command(DOCUMENT_CLOSE_ROW, json::object([("document", text(&id))])).is_some() {
                    let mut world = held(world);
                    world.leave(opening);
                    world.document = None;
                }
            }
            (Op::Open, _) => {
                let Some(answer) = command(DOCUMENT_OPEN_ROW, json::object([("file", text(FILE))])) else { return };
                if name(&answer, "document") == SESSION_DOCUMENT || answer.get("made") != Some(&Value::Bool(true)) {
                    return;
                }
                let (id, opening) = (name(&answer, "document"), number(&answer));
                let mut w = held(world);
                w.running[me].taken =
                    Some(Taken { owner: Owner::Text(session, opening), revision: (opening as u64, 0) });
                w.tell(me, FILE, &name(&answer, "sha256"));
                if w.session == session {
                    let open = docs.with(|s| s.document(&id)).unwrap();
                    w.text(opening, name(&open, "contents").as_bytes());
                    if w.document().is_none() {
                        w.document = Some((id, opening));
                    }
                }
            }
            (Op::ExitAndResume, _) => {
                let Some(answer) = command(EXIT_ROW, json::object([])) else { return };
                let mut w = held(world);
                let file = name(&answer, "file");
                let hash = name(&answer, "sha256");
                if let Some(records) = answer.get("written").and_then(Value::as_array) {
                    // Retries report prior publications too. Compare the final digest of each file.
                    for target in [LOG, file.as_str()] {
                        let last = records.iter().rev().find(|r| name(r, "file") == target).unwrap();
                        assert_eq!(name(last, "sha256"), hash);
                    }
                } else {
                    assert_eq!(file, LOG);
                }
                w.tell(me, LOG, &hash);
                if file != LOG {
                    w.tell(me, &file, &hash);
                }
                if w.session != session {
                    return;
                }
                if docs.with(|s| s.inventory()) != w.running[me].taken.unwrap().revision.0 {
                    w.broken.push("exit acknowledged a stale inventory");
                }
                let expected = drafts(&docs);
                drop(w);
                finish(true);
                drop(docs);
                let mut w = held(world);
                w.running[me].store = None;
                let openings: Vec<i64> = w.texts.keys().copied().collect();
                openings.into_iter().for_each(|opening| w.leave(opening));
                (w.document, w.docs) = (None, None);
                w.session += 1;
                w.open_session();
                let again = w.docs();
                let occupied = w.running[other].store.is_some();
                self.quiet.set(true);
                let result = again.restore();
                self.quiet.set(false);
                if occupied {
                    assert!(result.is_err() && w.open().is_empty());
                    assert_ne!(again.with(|s| s.drafts()).get("unread"), Some(&Value::Null));
                    w.pending = Some(expected);
                } else {
                    w.restored(&expected, result.is_ok());
                }
            }
            (_, None) => {}
        }
    }
}

impl Side {
    fn new(me: usize) -> Side {
        let ((tasks, given), (go, gone), (came, at)) = (channel::<(Task, Held)>(), channel(), channel());
        std::thread::spawn(move || {
            let (world, whole, quiet) = (RefCell::default(), Cell::default(), Cell::default());
            let steps = Rc::new(Steps { me, world, go: gone, at: came, whole, quiet });
            let points = steps.clone();
            on_points(Some(Box::new(move |point| points.pass(point))));
            for (task, world) in given {
                *steps.world.borrow_mut() = Some(world.clone());
                steps.whole.set(task.whole);
                for op in task.ops {
                    steps.stop(At::Begin);
                    steps.run(op, &world);
                    let mut w = held(&world);
                    w.running[me].store = None;
                    w.running[me].export = None;
                    if w.running[1 - me].store.is_none() {
                        if let Some(expected) = w.pending.take() {
                            let ok = w.docs().restore().is_ok();
                            w.restored(&expected, ok);
                        }
                    }
                }
                steps.world.borrow_mut().take();
                drop(world);
                steps.at.send(At::Over).expect("the walk goes on");
            }
        });
        Side { tasks, go, at }
    }
}

/// A side as the walk sees it.
#[derive(Clone, Copy, PartialEq)]
enum Now {
    Goes,
    /// It waits for the other one, which had gone so many steps then.
    Waits(u64),
    Over,
}

/// Runs both tasks in the order that `path` says, a choice and how many there were for each step, and in the first order
/// from its end on, which it adds. Answers the steps and what broke.
fn play(
    sides: &[Side; 2],
    tasks: &[Task; 2],
    world: World,
    path: &mut Vec<(usize, usize)>,
) -> (String, Vec<&'static str>) {
    let world = Arc::new(Mutex::new(world));
    let mut order = String::new();
    let mut now = [Now::Goes; 2];
    for (side, task) in sides.iter().zip(tasks) {
        side.tasks.send((task.clone(), world.clone())).expect("a side works");
        assert_eq!(side.at.recv().expect("a side works"), At::Begin);
    }
    let mut steps = [0u64; 2];
    for depth in 0.. {
        let mut choices = Vec::new();
        for side in 0..2 {
            match now[side] {
                Now::Goes => choices.push((side, true)),
                Now::Waits(since) => {
                    choices.extend((steps[1 - side] > since).then_some((side, true)));
                    // Its time can be over at any step.
                    choices.push((side, false));
                }
                Now::Over => {}
            }
        }
        if choices.is_empty() {
            break;
        }
        if depth == path.len() {
            path.push((0, choices.len()));
        }
        assert_eq!(path[depth].1, choices.len(), "a run is the same each time: {order}");
        let (side, again) = choices[path[depth].0];
        sides[side].go.send(again).expect("a side works");
        let at = sides[side].at.recv().unwrap_or_else(|_| panic!("side {side} broke down after {order}"));
        steps[side] += 1;
        now[side] = match at {
            At::Over => Now::Over,
            At::Point(Point::Waits) => Now::Waits(steps[1 - side]),
            _ => Now::Goes,
        };
        let mut world = held(&world);
        if at == At::Over {
            world.look(side);
        }
        world.now += 1;
        let what = if again { "" } else { "gives up, " };
        order += &format!(" {}:{what}{at:?}", ["A", "B"][side]);
    }
    let mut world = Arc::into_inner(world).expect("both sides are over").into_inner().unwrap();
    if now != [Now::Over; 2] {
        world.broken.push("both sides wait for each other");
        return (order, world.broken);
    }
    assert!(world.pending.is_none());
    world.end();
    (order, world.broken)
}

/// What broke, by its kind and the operations of both sides: how often, and the first order that did it.
type Found = BTreeMap<(&'static str, String), (usize, String)>;

/// Every order of the steps of each case.
fn walk(cases: &[([Task; 2], Start)]) -> (usize, Found) {
    let (next, runs) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let found = Mutex::new(BTreeMap::new());
    let work = || {
        let mut rig = Rig::new();
        let mut count = 0;
        let mut seeded = false;
        let sides = [Side::new(0), Side::new(1)];
        while let Some((tasks, start)) = cases.get(next.fetch_add(1, Ordering::SeqCst)) {
            let mut path = Vec::new();
            loop {
                if count == 8000 {
                    rig = Rig::new();
                    count = 0;
                }
                // The pair walk starts undo with a legal move. Triples also try stale undo on
                // the original empty journal, including stop/undo races with an export.
                let seed = tasks[1].ops.len() == 1 && tasks.iter().any(|t| t.ops.contains(&Op::Undo));
                if seed || seeded {
                    let mut driver = Driver::new();
                    if seed {
                        driver.seed_move();
                    }
                    *rig.history.lock().unwrap() = driver;
                    seeded = seed;
                }
                count += 1;
                let (order, broken) = play(&sides, tasks, World::new(rig.clone(), *start), &mut path);
                runs.fetch_add(1, Ordering::SeqCst);
                for kind in broken {
                    let sides = format!("A {:?}, B {:?}", tasks[0].ops, tasks[1].ops);
                    let mut found = found.lock().unwrap();
                    found.entry((kind, sides)).or_insert_with(|| (0, format!("{start:?}:{order}"))).0 += 1;
                }
                // The next order: the last step that had another choice takes it.
                while path.pop_if(|(choice, choices)| *choice + 1 == *choices).is_some() {}
                match path.last_mut() {
                    Some((choice, _)) => *choice += 1,
                    None => break,
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(work);
        }
    });
    (runs.into_inner(), found.into_inner().unwrap())
}

fn holds(cases: &[([Task; 2], Start)], least: usize) {
    let (runs, found) = walk(cases);
    let line = |((kind, sides), (count, first)): (&(&str, String), &(usize, String))| {
        format!("{kind}: {sides}: {count} orders, first {first}")
    };
    let broken: Vec<String> = found.iter().map(line).collect();
    println!("{} cases, {runs} orders", cases.len());
    assert!(broken.is_empty(), "of {runs} orders\n{}", broken.join("\n"));
    assert!(runs >= least, "only {runs} orders ran");
}

const STARTS: [Start; 3] = [Start::Untitled, Start::Opened, Start::Edited];

/// Every pair of operations, in every order of their steps.
#[test]
fn every_order_of_two_operations_keeps_every_text() {
    let mut cases = Vec::new();
    for start in STARTS {
        for (i, one) in OPS.iter().enumerate() {
            for other in &OPS[i..] {
                let task = |op: &Op| Task { ops: vec![*op], whole: false };
                cases.push(([task(one), task(other)], start));
            }
        }
    }
    holds(&cases, 1000);
}

/// Every operation, step by step, with every two others in its gaps, one after the other: what the first of them leaves the
/// file and the document in is what the second one finds, and what the operation under way finds when it goes on.
#[test]
fn every_two_operations_in_the_gaps_of_a_third_keep_every_text() {
    holds(&threes(true), 10_000);
}

/// The same with the steps of all three, in every order.
#[test]
#[ignore = "slow: all interleavings; every_two_operations_in_the_gaps_of_a_third is the fast one"]
fn every_order_of_three_operations_keeps_every_text() {
    holds(&threes(false), 100_000);
}

/// Each operation that takes time on one side, and every two operations on the other one, each `whole` or not.
fn threes(whole: bool) -> Vec<([Task; 2], Start)> {
    let mut cases = Vec::new();
    for start in STARTS {
        for one in OPS.iter().filter(|op| !matches!(op, Op::Edit | Op::Revert | Op::Close | Op::Stop | Op::Undo)) {
            for second in OPS {
                for third in OPS {
                    let long = Task { ops: vec![*one], whole: false };
                    cases.push(([long, Task { ops: vec![second, third], whole }], start));
                }
            }
        }
    }
    cases
}

#[test]
fn r4_10_equal_revision_is_not_a_later_snapshot() {
    let mut world = World::new(Rig::new(), Start::Opened);
    world.running[0].taken = world.told[FILE].taken;
    world.running[0].waited = true;
    world.files.put(FILE, b"different");
    world.look(0);
    assert!(!world.broken.is_empty());
    let item = |owner, n| Some(Taken { owner, revision: (n, 0) });
    for owner in [Owner::Text(0, 1), Owner::Session(0)] {
        let (old, new) = (item(owner, 1), item(owner, 2));
        assert!(later(true, old, new));
        assert!(!later(false, old, new));
        assert!(!later(true, old, old));
        assert!(!later(true, old, item(Owner::Text(0, 2), 3)));
        assert!(!later(true, old, item(Owner::Text(1, 1), 3)));
        assert!(!later(true, old, item(Owner::Session(1), 3)));
        assert!(!later(true, old, None), "an export has no turn");
    }
}

#[test]
fn r4_11_stale_internal_log_is_detected() {
    let rig = Rig::new();
    let mut world = World::new(rig.clone(), Start::Opened);
    world.own.put(LOG, b"stale");
    world.look(0);
    world.end();
    assert!(!world.broken.is_empty());

    let mut world = World::new(rig.clone(), Start::Opened);
    world.running[0].published = world.files.get(FILE);
    world.export_result(0, None);
    assert_eq!(world.broken.len(), 1, "publication after cancellation");
    world.export_result(
        0,
        Some(json::object([("file", text(FILE)), ("format", text("c600log")), ("sha256", text("wrong"))])),
    );
    assert_eq!(world.broken.len(), 2, "a false digest");
    let mut world = World::new(rig, Start::Opened);
    let expected = vec![(FILE.to_owned(), FIRST.to_vec())];
    world.restored(&expected, false);
    world.restored(&expected, true);
    assert_eq!(world.broken.len(), 1, "a successful retry must not hide a failed first restore");
}

/// Inject the observable effects of R3-01 and R3-02 into the walk's own checks.
#[test]
fn late_export_and_clean_close_mutations_are_detected() {
    let rig = Rig::new();
    let mut world = World::new(rig.clone(), Start::Opened);
    world.running[0].admitted = world.now;
    world.now += 1;
    world.running[1].admitted = world.now;
    world.files.put(FILE, b"saved");
    world.tell(1, FILE, &c600_digest::sha256_hex(b"saved"));
    world.files.put(FILE, b"older export");
    world.look(0);
    assert_eq!(world.broken.len(), 1);

    let mut world = World::new(rig, Start::Opened);
    let mut docs = world.docs();
    docs.close(FILE, false).unwrap();
    world.leave(1);
    world.files.put(FILE, b"late save after revert");
    world.end();
    assert!(world.broken.contains(&"a text is lost"));
}
