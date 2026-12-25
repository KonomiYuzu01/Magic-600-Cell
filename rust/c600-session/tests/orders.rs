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

use c600_command::{CommandLayer, DocumentKind, Documents, LogFormat, Secret, Table, SESSION_DOCUMENT};
use c600_kernel::json::Value;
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
    Close,
    Open,
    /// The exit, and the next opening of the session.
    ExitAndResume,
}

const OPS: [Op; 10] = [
    Op::Edit,
    Op::Revert,
    Op::Save,
    Op::SaveAsSame,
    Op::SaveAsOther,
    Op::SaveSession,
    Op::ExportSame,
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

/// What an operation took to write: a text of the document, by its number, or the live session's log, by its step.
#[derive(Clone, Copy)]
enum Taken {
    Text(u64),
    Session(u64),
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
#[derive(Clone, Copy, Default)]
struct Running {
    admitted: u64,
    /// Whether it saves the document, and not the live session.
    saves: bool,
    taken: Option<Taken>,
}

struct World {
    /// The steps so far.
    now: u64,
    layer: Arc<Mutex<CommandLayer<JournalStore>>>,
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
    broken: Vec<&'static str>,
}

fn number(answer: &Value) -> i64 {
    answer.get("number").and_then(Value::as_i64).unwrap_or(-1)
}

fn name(answer: &Value, field: &str) -> String {
    answer.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

impl World {
    fn new(layer: Arc<Mutex<CommandLayer<JournalStore>>>, start: Start) -> World {
        let mut world = World {
            now: 1,
            layer,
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
            running: [Running::default(); 2],
            seen: BTreeMap::new(),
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
            world.told.insert(FILE, Told { bytes: FIRST.to_vec(), taken: Some(Taken::Text(1)), at: 0 });
        }
        world
    }

    fn docs(&self) -> SharedDocuments {
        self.docs.clone().expect("a session is open")
    }

    /// Opens the session, new or again, over the same files.
    fn open_session(&mut self) {
        let layer = self.layer.lock().unwrap_or_else(PoisonError::into_inner);
        let (history, table) = (layer.store().history_reader(), layer.table().clone());
        let mut store = DocumentStore::new(common::kernel(), table, history, Box::new(self.files.clone()), LOG);
        store.set_session_files(Box::new(self.own.clone()));
        store.set_places(self.places.clone());
        self.docs = Some(SharedDocuments::new(store));
    }

    /// The document that the operations are about, while it is open.
    fn document(&self) -> Option<(String, i64)> {
        let (id, opening) = self.document.clone()?;
        let open = self.docs().with(|store| store.document(&id)).ok()?;
        (number(&open) == opening).then_some((id, opening))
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
        let by = self.running[side];
        for file in [FILE, OTHER] {
            let bytes = self.files.get(file);
            if self.seen.get(file) == Some(&bytes) || (bytes.is_none() && !self.seen.contains_key(file)) {
                continue;
            }
            if let Some(told) = self.told.get(file).filter(|told| by.admitted <= told.at) {
                let later = match (by.taken, told.taken) {
                    (Some(Taken::Text(new)), Some(Taken::Text(old))) => new >= old,
                    (Some(Taken::Session(new)), Some(Taken::Session(old))) => new >= old,
                    _ => false,
                };
                if !later {
                    self.broken.push("an acknowledged text is replaced by an older one");
                }
            }
            for left in self.left.iter_mut().filter(|left| by.admitted > left.at && left.files.contains(&file)) {
                left.done = true;
            }
            self.seen.insert(file, bytes);
        }
    }

    /// The solver was told that `file` holds what `side` took, with this digest.
    fn tell(&mut self, side: usize, file: &str, sha256: Option<&str>) {
        self.look(side);
        let file = if file == FILE { FILE } else { OTHER };
        let bytes = self.files.get(file).unwrap_or_default();
        if sha256.is_some_and(|sha256| c600_digest::sha256_hex(&bytes) != sha256) {
            self.broken.push("the solver was told of a text that the file does not hold");
        }
        self.told.insert(file, Told { bytes, taken: self.running[side].taken, at: self.now });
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
            world.look(self.me);
            if point == Point::Taken {
                let text = world.document().and_then(|(_, number)| world.texts.get(&number).map(|text| text.1));
                let taken =
                    if world.running[self.me].saves { text.map(Taken::Text) } else { Some(Taken::Session(world.now)) };
                world.running[self.me].taken = taken;
            }
            if point == Point::Told {
                world.tell(self.me, FILE, None);
            }
        }
        (self.whole.get() && point != Point::Waits) || self.stop(At::Point(point))
    }

    fn run(&self, op: Op, world: &Held) {
        let me = self.me;
        let (mut docs, document, session) = {
            let mut world = held(world);
            let saves = matches!(op, Op::Save | Op::SaveAsSame | Op::SaveAsOther);
            world.running[me] = Running { admitted: world.now, saves, taken: None };
            (world.docs(), world.document(), world.session)
        };
        let saved = |answer: Result<Value, c600_command::Error>| {
            if let Ok(answer) = answer {
                held(world).tell(me, &name(&answer, "file"), Some(&name(&answer, "sha256")));
            }
        };
        match (op, document) {
            (Op::Edit | Op::Revert, Some((id, opening))) => {
                let mut world = held(world);
                let edited = format!("text {}", world.count + 1).into_bytes();
                let bytes = if op == Op::Edit { edited } else { FIRST.to_vec() };
                docs.with(|store| store.edit(&id, &bytes)).unwrap();
                world.text(opening, &bytes);
            }
            (Op::Save, Some((id, _))) => saved(docs.save(&id)),
            (Op::SaveAsSame, Some((id, _))) => saved(docs.save_as(&id, FILE)),
            (Op::SaveAsOther, Some((id, _))) => saved(docs.save_as(&id, OTHER)),
            (Op::SaveSession, _) => saved(docs.save_as(SESSION_DOCUMENT, FILE)),
            (Op::ExportSame, _) => {
                let Ok(reserved) = docs.reserve(LogFormat::Log, FILE) else { return };
                let mut worker = docs.worker(Arc::default());
                drop(docs);
                if !self.whole.get() {
                    self.stop(At::Begin);
                }
                let _ = worker.export_reserved(LogFormat::Log, FILE, &reserved);
            }
            (Op::Close, Some((id, opening))) => {
                let mut world = held(world);
                if docs.close(&id, false).is_ok() {
                    world.leave(opening);
                    world.document = None;
                }
            }
            (Op::Open, _) => {
                let Ok(answer) = docs.open(FILE) else { return };
                if name(&answer, "document") == SESSION_DOCUMENT || answer.get("made") != Some(&Value::Bool(true)) {
                    return;
                }
                let (id, opening) = (name(&answer, "document"), number(&answer));
                let mut world = held(world);
                let bytes = docs.with(|store| store.document(&id)).map(|open| name(&open, "contents").into_bytes());
                world.count += 1;
                world.running[me].taken = Some(Taken::Text(world.count));
                world.tell(me, FILE, Some(&name(&answer, "sha256")));
                if world.session == session {
                    world.text(opening, &bytes.unwrap());
                    if world.document().is_none() {
                        world.document = Some((id, opening));
                    }
                }
            }
            (Op::ExitAndResume, _) => {
                if docs.exit().is_err() {
                    return;
                }
                drop(docs);
                let again = {
                    let mut world = held(world);
                    if world.session != session {
                        return;
                    }
                    let openings: Vec<i64> = world.texts.keys().copied().collect();
                    openings.into_iter().for_each(|opening| world.leave(opening));
                    (world.document, world.docs) = (None, None);
                    world.session += 1;
                    world.open_session();
                    world.docs()
                };
                self.quiet.set(true);
                let _ = again.restore();
                self.quiet.set(false);
                held(world).came_back();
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
        world.look(side);
        world.now += 1;
        let what = if again { "" } else { "gives up, " };
        order += &format!(" {}:{what}{at:?}", ["A", "B"][side]);
    }
    let mut world = Arc::into_inner(world).expect("both sides are over").into_inner().unwrap();
    if now != [Now::Over; 2] {
        world.broken.push("both sides wait for each other");
        return (order, world.broken);
    }
    // The next save or exit of the session reads its log again, if it was not to be had before.
    let _ = world.docs().restore();
    world.came_back();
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
        let journal = JournalStore::create(Box::new(MemDisk::new())).expect("an empty disk takes a session");
        let k = common::kernel();
        let secret = Secret::fixed([7; 32]);
        let layer = CommandLayer::new(k.clone(), Table::h08(), secret, journal, "s1", k.solved(), ProtectedSet::none());
        let layer = Arc::new(Mutex::new(layer));
        let sides = [Side::new(0), Side::new(1)];
        while let Some((tasks, start)) = cases.get(next.fetch_add(1, Ordering::SeqCst)) {
            let mut path = Vec::new();
            loop {
                let (order, broken) = play(&sides, tasks, World::new(layer.clone(), *start), &mut path);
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
        for _ in 0..4 {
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
#[ignore = "slow: 750,000 orders, about seven minutes; every_two_operations_in_the_gaps_of_a_third is the fast one"]
fn every_order_of_three_operations_keeps_every_text() {
    holds(&threes(false), 100_000);
}

/// Each operation that takes time on one side, and every two operations on the other one, each `whole` or not.
fn threes(whole: bool) -> Vec<([Task; 2], Start)> {
    let mut cases = Vec::new();
    for start in STARTS {
        for one in OPS.iter().filter(|op| !matches!(op, Op::Edit | Op::Revert | Op::Close)) {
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
