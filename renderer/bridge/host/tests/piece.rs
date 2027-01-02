//! K2 P5-H, the page of a piece (`solve.piece`; ADR-D01.24, revision 7) through the host's C interface, over the bridge's C
//! shim and the fake core: the steps that moved it, the filters and sets of the solver that hold it, and the solver's
//! macros that move it. What the page must say is worked out here a second time and slowly: from the state after each step,
//! and from the whole puzzle after each macro. What must never happen:
//!
//! 1. A step is missing, stands twice, or is of a line on which the solver is not.
//! 2. A place is told that is not known.
//! 3. A macro is listed that leaves the piece as it stands, or the list says more of a macro than which one it is.
//! 4. A list that is not worked out yet looks like an empty one, or one of an earlier state like the present one.
//! 5. An answer waits for the thread that works beside the frame.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_command::{
    CommandLayer, Direction, FrameChain, FrameStamp, HeadlessFrames, JobOutput, Overlay, PresentedFrame, RecordValue,
    Secret, Shell, ShownPreview, Status, Table,
};
use c600_jumble::levels;
use c600_jumble::state::Status as Admission;
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Snapshot, PIECES};
use c600_render::FakeCore;
use c600_session::command_store::SessionDisk;
use c600_session::JournalStore;
use c600_shell_host::filters::{m6h_filter_mask, m6h_filter_prepare, m6h_filters};
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::preload::load_exact;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::turns::{Head, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const CAPS: usize = 600;
/// How long a test waits for a list before it says that none comes.
const NEVER: Duration = Duration::from_secs(300);

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: &Path) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).expect("the model"))).clone()
}

fn exact() -> &'static Exact {
    static EXACT: OnceLock<Arc<Exact>> = OnceLock::new();
    EXACT.get_or_init(|| load_exact(&checkout().join("assets")).expect("the exact model"))
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn int(value: impl TryInto<i64>) -> Value {
    Value::Int(value.try_into().ok().expect("a number"))
}

fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(values.into_iter().collect())
}

fn numbers(values: &[i64]) -> Value {
    list(values.iter().copied().map(Value::Int))
}

fn parsed(value: &str) -> Value {
    json::parse(value.as_bytes()).expect("JSON")
}

#[track_caller]
fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(value, |value, key| {
        value.get(key).unwrap_or_else(|| panic!("no `{key}` of `{path}` in {}", value.canonical()))
    })
}

#[track_caller]
fn rows<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    at(value, path).as_array().unwrap_or_else(|| panic!("`{path}` is no list in {}", value.canonical()))
}

/// The recipe of one word.
fn recipe(letters: &[i64]) -> Value {
    list([json::object([("kind", text("word")), ("moves", numbers(letters))])])
}

/// A series of numbers that is the same in every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % count
    }
}

/// How a piece stands: the place whose stickers it covers, if it stands on one, and the slot of each of its stickers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stand {
    place: Option<u32>,
    turned: Vec<i64>,
}

fn stands(state: &Snapshot, pieces: &[u32]) -> Vec<Stand> {
    let named: Vec<i64> = pieces.iter().map(|&piece| i64::from(piece)).collect();
    let found = kernel().positions(state, &named).expect("pieces of the model");
    let stand = |at: &c600_kernel::PiecePosition| Stand {
        place: at.position.map(|place| place as u32),
        turned: at.slots.iter().map(|&slot| i64::from(slot)).collect(),
    };
    found.iter().map(stand).collect()
}

/// The state that `letters` make of `state`, over the whole puzzle.
fn after(state: &Snapshot, letters: &[i64]) -> Snapshot {
    let (kernel, none) = (kernel(), ProtectedSet::none());
    let recipe = kernel.recipe(&recipe(letters)).expect("a word");
    let mut goes_on = || true;
    match kernel.derive_while(ProtectionMode::Net, state, &recipe, &none, &mut goes_on).expect("a state") {
        Some(Derivation::Derived(derived)) => derived.state,
        _ => panic!("no state after {letters:?}"),
    }
}

/// Caps that share pieces with cap 0, itself first: the ones with the most of them.
fn caps(count: usize) -> Vec<usize> {
    let model = &exact().model;
    let first: BTreeSet<u32> = model.cap_members(0).iter().copied().collect();
    let mut caps: Vec<(usize, usize)> = (0..600)
        .map(|cap| (model.cap_members(cap).iter().filter(|piece| first.contains(piece)).count(), cap))
        .collect();
    caps.sort_by_key(|&(shared, cap)| (std::cmp::Reverse(shared), cap));
    assert_eq!(caps[0].1, 0);
    caps.into_iter().take(count).map(|(_, cap)| cap).collect()
}

/// Pieces that stand in several of `caps`, one of each orbit, the centre of cap 0, and one that no turn there reaches.
fn watched(caps: &[usize]) -> Vec<u32> {
    let model = &exact().model;
    let shared = |piece: usize| caps.iter().filter(|&&cap| model.in_sig(piece, cap)).count();
    let mut pieces: Vec<usize> = (0..PIECES).collect();
    pieces.sort_by_key(|&piece| (std::cmp::Reverse(shared(piece)), piece));
    let mut orbits = BTreeSet::new();
    let mut found: Vec<u32> = pieces
        .iter()
        .filter(|&&piece| orbits.insert(exact().regions.rep_of(piece).0))
        .map(|&piece| piece as u32)
        .collect();
    found.truncate(14);
    let far = (0..PIECES).find(|&piece| shared(piece) == 0).expect("a piece beside the caps");
    found.push(far as u32);
    found
}

// ----- the slow walk

/// A line: its steps in order, each with the number of the state after it.
type Line = Vec<(u64, usize)>;

/// The solve as the test writes it down: every state, the line, and the lines that a step back or forward leads to.
struct Walk {
    pieces: Vec<u32>,
    /// How the pieces stand in each state; the first is the start.
    states: Vec<Vec<Stand>>,
    line: Line,
    before: Vec<Line>,
    undone: Vec<Line>,
}

impl Walk {
    fn new(pieces: Vec<u32>) -> Walk {
        let states = vec![stands(&kernel().solved(), &pieces)];
        Walk { pieces, states, line: Vec::new(), before: Vec::new(), undone: Vec::new() }
    }

    fn goes(&mut self, line: Line) {
        self.before.push(std::mem::replace(&mut self.line, line));
        self.undone.clear();
    }

    fn step(&mut self, step: u64, state: Vec<Stand>) {
        self.states.push(state);
        let mut line = self.line.clone();
        line.push((step, self.states.len() - 1));
        self.goes(line);
    }

    fn back(&mut self) {
        let line = self.before.pop().expect("a step to take back");
        self.undone.push(std::mem::replace(&mut self.line, line));
    }

    fn forward(&mut self) {
        let line = self.undone.pop().expect("a step that was taken back");
        self.before.push(std::mem::replace(&mut self.line, line));
    }

    /// The steps that moved or turned the piece number `piece` of the watched ones, the newest first.
    fn steps(&self, piece: usize) -> Vec<Value> {
        let place = |stand: &Stand| stand.place.map_or(Value::Null, int);
        let mut now = &self.states[0][piece];
        let mut steps = Vec::new();
        for &(step, state) in &self.line {
            let then = std::mem::replace(&mut now, &self.states[state][piece]);
            if then != now {
                steps.push(json::object([("step", int(step)), ("from", place(then)), ("to", place(now))]));
            }
        }
        steps.reverse();
        steps
    }
}

// ----- a solve that is made without a window

/// The solve in a folder, open in a layer over its journal and shown by nothing.
struct Built {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Built {
    fn open(folder: &Path) -> Built {
        let disk = SessionDisk::existing(folder).expect("the session's folder");
        let (store, secret) = (JournalStore::open(Box::new(disk)).expect("the journal"), Secret::launch());
        let table = Table::h08().with_drafts();
        let mut layer = CommandLayer::open(kernel(), table, secret.clone(), store).expect("the solve");
        c600_tools::workspace::install(&mut layer);
        // No test here has the tool that saves a set: `Built::set` writes what it would.
        let overlay = Overlay { module: "tools/representations".into(), entry: "save_set".into() };
        layer.serve_row("set.save", overlay).expect("the row");
        Built { layer, shell: Shell::new(secret, "built"), frames: HeadlessFrames::new() }
    }

    #[track_caller]
    fn run(&mut self, row: &str, args: Value) -> Status {
        let status = self.shell.invoke(&mut self.layer, row, args).expect("a receipt").status;
        assert_eq!(status.code(), None, "{row}: {status:?}");
        status
    }

    /// Commits the recipe `steps` and gives the number of its step.
    fn commit(&mut self, steps: &Value) -> u64 {
        let Status::Running(id) = self.run("operation.preview", c600_command::draft_args(steps)) else {
            panic!("no preview")
        };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).expect("a frame");
        self.run("operation.execute", json::object([("preview", int(id))]));
        self.layer.position().order
    }

    fn step(&mut self, direction: Direction) {
        let hint = self.layer.undo_hint(direction).expect("a step").to_json();
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.run(row, json::object([("hint", hint), ("confirm", Value::Bool(true))]));
    }

    fn mark(&mut self, name: &str) {
        let revision = self.layer.revision().to_json();
        let args = [("name", text(name)), ("revision", revision), ("confirm", Value::Bool(false))];
        self.run("session.checkpoint.save", json::object(args));
    }

    /// Whether the return to the mark `name` was one: none leads to the state that is there already.
    fn go_back_to(&mut self, name: &str) -> bool {
        let mark = json::object([("record", text(&format!("checkpoint/{name}"))), ("version", int(1))]);
        let args = json::object([("checkpoint", mark), ("confirm", Value::Bool(true))]);
        let status = self.shell.invoke(&mut self.layer, "session.checkpoint.restore", args).expect("a receipt").status;
        match &status {
            Status::Refused(error) if error.detail.starts_with("The puzzle stands as it did") => false,
            _ => {
                assert!(matches!(status, Status::Committed(_)), "{status:?}");
                true
            }
        }
    }

    fn keep(&mut self, name: &str, word: Value) {
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        self.run("macro.save", json::object(args));
    }

    /// Saves a set as the tool of its row does, whose run no test here has.
    fn set(&mut self, name: &str, kind: &str, members: &[u32]) {
        let numbers = members.iter().copied().map(int);
        let args = [("kind", text(kind)), ("members", list(numbers)), ("name", text(name))];
        let Status::Running(job) = self.run("set.save", json::object(args)) else { panic!("no job") };
        self.layer.take_program_job().expect("the job");
        let member = |member: &u32| json::object([("int", text(&member.to_string()))]);
        let payload = [("kind", text(kind)), ("members", list(members.iter().map(member))), ("name", text(name))];
        let provenance = String::from_utf8(c600_tools::tool::named_word_block()).expect("UTF-8");
        let record = RecordValue { payload: json::object(payload), provenance };
        let records = [("set.save".to_owned(), record)].into_iter().collect();
        let output = JobOutput { value: Value::Null, views: Vec::new(), records };
        let done = self.layer.finish_program_job_with(job, Ok(output)).expect("a receipt");
        assert_eq!(done.status.code(), None, "{:?}", done.status);
    }
}

// ----- the host

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    root: PathBuf,
}

impl Run {
    /// A host with a new solve open.
    fn new(name: &str) -> Run {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("piece-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test's folder");
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let (assets, mut host) = (path(&checkout().join("assets")), ptr::null_mut());
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
        let run = Run { shim, host, root };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run.lifecycle("session.new", &[("confirm", Value::Bool(true))]);
        run
    }

    fn folder(&self) -> PathBuf {
        self.root.join("session")
    }

    fn lifecycle(&self, row: &str, more: &[(&str, Value)]) {
        let menu = path(&checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        let mut args = vec![("session", text(&path(&self.folder()))), ("menu", text(&menu))];
        args.extend(more.iter().cloned());
        let args = Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect());
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) });
        self.settle();
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) });
    }

    /// Lets `build` go on with the solve while no window has it, and opens it again.
    fn build<T>(&self, build: impl FnOnce(&mut Built) -> T) -> T {
        self.close();
        let mut built = Built::open(&self.folder());
        let made = build(&mut built);
        drop(built);
        self.lifecycle("session.resume", &[]);
        made
    }

    fn text(&self, call: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a live handle, and a buffer of the size that the call gave.
        unsafe {
            assert_eq!(call(self.host, ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
            let mut buffer = vec![0; size as usize];
            assert_eq!(call(self.host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
            buffer.pop();
            String::from_utf8(buffer).expect("UTF-8")
        }
    }

    fn answer(&self) -> Value {
        parsed(&self.text(m6h_answer))
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.text(m6h_last_error));
    }

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
            unsafe { (*self.shim).fake.complete() };
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn turns(&self) -> &mut Turns {
        // SAFETY: a live handle, used on this thread only and between calls.
        unsafe { (*self.host).turns_for_test() }
    }

    fn state(&self) -> Snapshot {
        self.turns().state().expect("a state")
    }

    /// Sends `row` and gives its answer.
    fn send(&self, row: &str, args: &Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.answer()
    }

    /// The receipt of `row` once it has ended, which must be well.
    #[track_caller]
    fn done(&self, row: &str, args: &Value) -> Value {
        let sent = self.send(row, args);
        let receipt = self.until(row, || {
            let mut latest = 0;
            // SAFETY: a live handle and a writable number.
            self.ok(unsafe { m6h_receipts(self.host, 0, &mut latest) });
            let receipts = self.answer();
            rows(&receipts, "receipts").iter().find(|one| at(one, "command") == at(&sent, "command")).cloned()
        });
        assert_eq!(at(&receipt, "code"), &Value::Null, "{}", receipt.canonical());
        receipt
    }

    /// Pumps until `done` gives something.
    #[track_caller]
    fn until<T>(&self, what: &str, done: impl Fn() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(done) = done() {
                return done;
            }
            assert!(start.elapsed() < NEVER, "{what} does not come");
            std::thread::sleep(Duration::from_millis(1));
            self.settle();
        }
    }

    /// One committed turn of a key.
    fn press(&self, chord: &str) {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        assert_eq!(key.press, M6H_PRESS_COMMITTED);
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, b"{}".as_ptr(), 2) });
        self.answer()
    }

    /// The number of the step that an undo would take back.
    fn newest(&self) -> u64 {
        at(&self.status(), "mechanical/undo/target").as_i64().expect("a step") as u64
    }

    fn step(&self, way: &str) {
        let hint = at(&self.status(), &format!("mechanical/{way}")).clone();
        self.done(&format!("session.{way}"), &json::object([("hint", hint), ("confirm", Value::Bool(true))]));
    }

    fn revision(&self) -> Value {
        self.turns().revision_ref().expect("a revision")
    }

    /// One step of several turns with Jumble on, each an item of the menu at a cap.
    fn jumble_word(&self, word: &[(u32, u64)]) {
        let menu = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).expect("the menu's record");
        let menu = Menu::from_record(exact(), at(&json::parse(&menu).expect("JSON"), "menu")).expect("the pinned menu");
        let Head::Jumbled(_, mut state) = self.turns().head().expect("a head") else { panic!("Jumble is off") };
        let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
        let letter = |&(cap, item): &(u32, u64)| {
            let twist = menu.item_at(exact(), cap as usize, item as usize).expect("an item of the menu");
            assert_eq!(state.apply(exact(), &twist, None, &[]).expect("a turn").status, Admission::Admissible);
            let (request, menu) = (menu_request(&pin.set, &pin.order, item), Some(pin.clone()));
            let binding = Binding { request, cap, operation: Operation::MenuDirect, menu };
            let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
            let cap = fields.remove("cap").expect("a cap");
            json::object([("cap", cap), ("letter", Value::Object(fields))])
        };
        let letters = list(word.iter().map(letter));
        let draft = json::object([("draft", json::object([("letters", letters.clone())]))]);
        self.turns().invoke("operation.preview", draft).expect("a preview");
        let made = self.until("a preview of the word", || {
            self.turns().run_jobs().expect("the preview's job");
            self.turns().pending()
        });
        let shown = ShownPreview { id: made.id, literal: made.literal, base: made.state };
        let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: 1_000_000 };
        let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
        assert_eq!(self.turns().present(&frame).expect("a frame"), Some(made.id));
        let args = json::object([
            ("letters", letters),
            ("preview", int(made.id as i64)),
            ("orbits", list([])),
            ("post", text(&state.digest(exact()))),
            ("revision", self.revision()),
        ]);
        let receipt = self.turns().invoke("jumble.word.commit", args).expect("a commit");
        assert_eq!(receipt.status.name(), "committed", "{:?}", receipt.status);
    }

    fn cross(&self, row: &str) {
        self.done(row, &json::object([("revision", self.revision())]));
    }

    /// The whole answer of a reading.
    fn read(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) });
        self.answer()
    }

    #[track_caller]
    fn value(&self, request: &Value) -> Value {
        let answer = self.read(request);
        assert_eq!(at(&answer, "refused"), &Value::Null, "{}", answer.canonical());
        at(&answer, "value").clone()
    }

    /// One page of `piece` as it is answered at once.
    #[track_caller]
    fn page(&self, piece: u32, before: Value, limit: usize) -> Value {
        let page = self.value(&request(piece, before, limit));
        let names: Vec<&str> = page.as_object().expect("a page").keys().map(String::as_str).collect();
        assert_eq!(names, ["filters", "groups", "macros", "next", "pending", "piece", "steps"]);
        assert_eq!(at(&page, "piece"), &int(piece));
        for name in rows(&page, "pending") {
            let name = name.as_str().expect("the name of a list");
            assert!(["steps", "filters", "groups", "macros"].contains(&name), "{name}");
            assert_eq!(rows(&page, name), [], "a list that is not ready says nothing");
        }
        page
    }

    /// The page once every list of it is there.
    #[track_caller]
    fn whole(&self, piece: u32, before: Value, limit: usize) -> Value {
        self.until("a page", || {
            Some(self.page(piece, before.clone(), limit)).filter(|page| rows(page, "pending").is_empty())
        })
    }

    /// Every step of `piece`, from pages of `limit`.
    fn steps(&self, piece: u32, limit: usize) -> Vec<Value> {
        let (mut steps, mut before) = (Vec::new(), Value::Null);
        loop {
            let page = self.whole(piece, before, limit);
            let here = rows(&page, "steps");
            assert!(here.len() <= limit);
            steps.extend_from_slice(here);
            before = at(&page, "next").clone();
            if before == Value::Null {
                return steps;
            }
            assert_eq!(here.len(), limit, "only the last page is short");
            assert_eq!(Some(&before), here.last().map(|step| at(step, "step")));
        }
    }

    /// Every page of the watched pieces against the slow walk.
    #[track_caller]
    fn agrees(&self, walk: &Walk, when: &str) {
        for (number, &piece) in walk.pieces.iter().enumerate() {
            let steps = walk.steps(number);
            assert_eq!(self.steps(piece, 200), steps, "{when}: piece {piece}");
            assert_eq!(self.steps(piece, 7), steps, "{when}: piece {piece} in short pages");
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn request(piece: u32, before: Value, limit: usize) -> Value {
    json::object([("read", text("solve.piece")), ("piece", int(piece)), ("before", before), ("limit", int(limit))])
}

/// A journal of `count` commits in `built`, with steps back and forward, turns after them, marks and returns to them.
fn long_walk(built: &mut Built, walk: &mut Walk, caps: &[usize], count: usize) {
    let (mut dice, mut commits, mut marks) = (Dice(7), 0, Vec::<Line>::new());
    let (mut lines, mut returns) = (0, 0);
    while commits < count {
        match dice.below(100) {
            0..=71 => {
                let letter = |dice: &mut Dice| {
                    let turn = 2 * caps[dice.below(caps.len())] + 1 + dice.below(2);
                    if dice.below(2) == 0 {
                        turn as i64
                    } else {
                        -(turn as i64)
                    }
                };
                let letters: Vec<i64> = (0..1 + dice.below(4)).map(|_| letter(&mut dice)).collect();
                let mut steps = recipe(&letters);
                if commits % 60 == 59 {
                    let star = parsed(r#"{"kind":"star","orbit":3,"node":5,"sign":-1}"#);
                    let Value::Array(steps) = &mut steps else { unreachable!() };
                    steps.push(star);
                }
                lines += usize::from(!walk.undone.is_empty());
                let step = built.commit(&steps);
                walk.step(step, stands(built.layer.snapshot(), &walk.pieces));
                commits += 1;
            }
            72..=82 => {
                for _ in 0..(1 + dice.below(4)).min(walk.before.len()) {
                    built.step(Direction::Undo);
                    walk.back();
                }
            }
            83..=89 => {
                for _ in 0..(1 + dice.below(3)).min(walk.undone.len()) {
                    built.step(Direction::Redo);
                    walk.forward();
                }
            }
            90..=94 => {
                built.mark(&format!("m{}", marks.len()));
                marks.push(walk.line.clone());
            }
            _ if marks.is_empty() => {}
            _ => {
                // One of the newest three, so that the line grows.
                let mark = marks.len() - 1 - dice.below(marks.len().min(3));
                if built.go_back_to(&format!("m{mark}")) {
                    walk.goes(marks[mark].clone());
                    (commits, returns) = (commits + 1, returns + 1);
                }
            }
        }
        let line = walk.line.last().map_or(0, |&(_, state)| state);
        debug_assert!(line < walk.states.len());
    }
    assert!(lines >= 2 && returns >= 2, "{lines} lines and {returns} returns");
    let stands = stands(built.layer.snapshot(), &walk.pieces);
    assert_eq!(walk.states[walk.line.last().expect("a line").1], stands, "the slow walk follows the solve");
}

// ----- never 1

/// A step that takes back a part of an earlier one is a step. What makes a practice copy is none: there the first step of a
/// piece is from where the copy began, which is not home.
#[test]
fn a_part_taken_back_is_a_step_and_what_made_a_copy_is_none() {
    let run = Run::new("copy");
    let caps = caps(3);
    let mut walk = Walk::new(watched(&caps));
    let turn = |cap: usize| 2 * caps[cap] as i64 + 2;
    let entry = run.build(|built| {
        built.commit(&recipe(&[turn(0)]));
        built.commit(&recipe(&[turn(1), turn(0), -turn(2)]))
    });
    let mut state = kernel().solved();
    for (step, letters) in [(entry - 1, &[turn(0)][..]), (entry, &[turn(1), turn(0), -turn(2)])] {
        state = after(&state, letters);
        walk.step(step, stands(&state, &walk.pieces));
    }
    run.done("session.undo.partial", &json::object([("entry", int(entry as i64)), ("move", int(1))]));
    assert!(run.newest() > entry);
    walk.step(run.newest(), stands(&run.state(), &walk.pieces));
    run.agrees(&walk, "a part taken back");

    let copy = [("session", text(&path(&run.root.join("copy")))), ("confirm", Value::Bool(true))];
    run.lifecycle("session.practice", &copy);
    assert!(walk.pieces.iter().any(|&piece| place(&run.state(), piece) != piece), "the copy is of the turned puzzle");
    walk.states = vec![stands(&run.state(), &walk.pieces)];
    (walk.line, walk.before) = Default::default();
    run.agrees(&walk, "a copy");
    run.press("KeyJ");
    walk.step(run.newest(), stands(&run.state(), &walk.pieces));
    run.press("KeyK");
    walk.step(run.newest(), stands(&run.state(), &walk.pieces));
    assert!((0..walk.pieces.len()).any(|piece| walk.steps(piece).len() == 2), "a piece that both turns move");
    run.agrees(&walk, "turns in a copy");
}

// ----- never 1 and 4

/// The steps are those of the slow walk: after a journal of 300 commits, after each step that the solver makes while the
/// page is there, and after the solve was closed and opened again.
#[test]
fn the_steps_are_those_of_a_slow_walk() {
    let run = Run::new("walk");
    let caps = caps(6);
    let mut walk = Walk::new(watched(&caps));
    run.build(|built| long_walk(built, &mut walk, &caps, 300));
    let moved = (0..walk.pieces.len()).filter(|&piece| walk.steps(piece).len() > 30).count();
    assert!(moved >= 5, "only {moved} pieces are moved often");
    assert_eq!(walk.steps(walk.pieces.len() - 1), [], "no turn reaches the last piece");
    run.agrees(&walk, "opened");

    // The page of one piece stays while the solver turns, goes back and forward, and turns again.
    let turn = |run: &Run, walk: &mut Walk, chord: &str| {
        run.press(chord);
        walk.step(run.newest(), stands(&run.state(), &walk.pieces));
    };
    turn(&run, &mut walk, "KeyJ");
    run.agrees(&walk, "after a turn");
    for _ in 0..4 {
        run.step("undo");
        walk.back();
    }
    run.agrees(&walk, "after four steps back");
    for _ in 0..2 {
        run.step("redo");
        walk.forward();
    }
    run.agrees(&walk, "after two steps forward");
    turn(&run, &mut walk, "KeyK");
    turn(&run, &mut walk, "KeyJ");
    run.agrees(&walk, "on another line");

    run.close();
    run.lifecycle("session.resume", &[]);
    run.agrees(&walk, "opened again");
}

/// The first page of a changed solve says that its lists are not ready, or has the ones of the present state.
#[test]
fn no_page_has_the_lists_of_an_earlier_state() {
    let run = Run::new("earlier");
    run.press("KeyJ");
    let piece = exact().model.cap_members(moved_cap(&run.state()))[40];
    let mut walk = Walk::new(vec![piece]);
    walk.step(run.newest(), stands(&run.state(), &[piece]));
    assert_eq!(run.steps(piece, 50), walk.steps(0));
    for _ in 0..12 {
        run.step("undo");
        let now = run.page(piece, Value::Null, 50);
        assert_eq!(rows(&now, "steps"), []);
        run.step("redo");
        let now = run.page(piece, Value::Null, 50);
        let ready = !rows(&now, "pending").contains(&text("steps"));
        assert_eq!(rows(&now, "steps"), if ready { walk.steps(0) } else { Vec::new() });
    }
}

/// The cap that one turn from the solved state turned.
fn moved_cap(state: &Snapshot) -> usize {
    let moved = |piece: &u32| {
        let slots = levels::tables(exact()).expect("the tables").slots(*piece as usize).to_vec();
        slots.iter().any(|&slot| state.labels()[slot as usize] != slot as i32)
    };
    let model = &exact().model;
    let moved: BTreeSet<u32> = (0..PIECES as u32).filter(moved).collect();
    let holds = |cap: &usize| moved.iter().all(|&piece| model.in_sig(piece as usize, *cap));
    (0..600).find(holds).expect("one cap has every moved piece")
}

// ----- never 3

/// A word of turns at `caps` that ends with `piece` in its place and turned, from the solved state. A piece without a
/// symmetry has none.
fn turn_in_place(piece: u32, caps: &[usize]) -> Option<Vec<i64>> {
    let (exact, tables) = (exact(), levels::tables(exact()).expect("the tables"));
    let mut seen = BTreeSet::from([0u16]);
    let mut open = vec![(0u16, Vec::new())];
    while let Some((pose, word)) = (!open.is_empty()).then(|| open.remove(0)) {
        for letter in caps.iter().flat_map(|&cap| [2 * cap as i64 + 1, 2 * cap as i64 + 2, -(2 * cap as i64 + 2)]) {
            let turn = levels::primitive(exact, letter).expect("a turn");
            if !exact.model.in_sig(tables.image(exact, piece as usize, pose) as usize, turn.grip) {
                continue;
            }
            let next = exact.kplus.compose(turn.kidx.expect("a turn of the lattice"), pose);
            let word: Vec<i64> = word.iter().copied().chain([letter]).collect();
            let slots = tables.piece_slots(exact, piece as usize, next).expect("slots");
            if tables.image(exact, piece as usize, next) == piece && slots != tables.slots(piece as usize) {
                return Some(word);
            }
            if seen.insert(next) {
                open.push((next, word));
            }
        }
    }
    None
}

/// The page lists the macros that change how the piece stands now, in the order of the shelf, and says no more of them than
/// which they are. One that moves it only from another place comes when the piece is there.
#[test]
fn a_macro_is_listed_where_its_word_moves_the_piece() {
    let run = Run::new("macros");
    let (model, caps) = (&exact().model, caps(4));
    // A piece in the first cap that the first turn there brings into another one.
    let (first, other) = (2 * caps[0] as i64 + 2, caps[1]);
    let turned = after(&kernel().solved(), &[first]);
    let arrives = |piece: &u32| {
        let place = stands(&turned, &[*piece])[0].place.expect("a place") as usize;
        *piece as usize != place && !model.in_sig(*piece as usize, other) && model.in_sig(place, other)
    };
    let mut orbits = BTreeSet::new();
    let candidates = model.cap_members(caps[0]).iter().copied().filter(arrives);
    let mut candidates = candidates.filter(|&piece| orbits.insert(exact().regions.rep_of(piece as usize).0));
    let found = candidates.find_map(|piece| Some((piece, turn_in_place(piece, &caps)?)));
    let (piece, around) = found.expect("a piece that the turn brings into the other cap, and that turns in its place");
    let away = 2 * other as i64 + 2;
    let words: Vec<(&str, Vec<i64>)> = vec![
        ("zz first", vec![first]),
        ("Capital", vec![first, first]),
        ("only from there", vec![away]),
        ("there and back", vec![first, -first]),
        ("three times", vec![first, first, first]),
        ("around", around),
        ("beside", vec![first, away, -first]),
        ("a long one", (0..999).flat_map(|n| [2 * caps[n % 4] as i64 + 2, 2 * caps[n % 3] as i64 + 1]).collect()),
    ];
    run.build(|built| {
        for (name, word) in &words {
            built.keep(name, json::object([("recipe", recipe(word))]));
        }
        // A second version, and a macro whose newest version no longer moves the piece from where it stands.
        built.keep("Capital", json::object([("recipe", recipe(&[first]))]));
        built.keep("changed", json::object([("recipe", recipe(&[first]))]));
        built.keep("changed", json::object([("recipe", recipe(&[away]))]));
    });
    let save = |name: &str, word: Value| {
        let args = [("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)];
        run.done("macro.save", &json::object(args));
    };
    save("of the menu", parsed(r#"{"menu":[[0,17]]}"#));
    let words: Vec<(String, u64, Vec<i64>)> = {
        let version = |name: &str| if name == "Capital" { (2, vec![first]) } else { (1, Vec::new()) };
        let mut all: Vec<(String, u64, Vec<i64>)> = words
            .iter()
            .map(|(name, word)| {
                let (version, newer) = version(name);
                (format!("macro/{name}"), version, if newer.is_empty() { word.clone() } else { newer })
            })
            .collect();
        all.push(("macro/changed".to_owned(), 2, vec![away]));
        all
    };
    let library = run.value(&parsed(r#"{"read":"macro.library","limit":200,"after":null,"at":null}"#));
    let shelf: Vec<Value> = rows(&library, "macros").iter().map(|held| at(held, "reference").clone()).collect();
    assert_eq!(shelf.len(), words.len() + 1, "the macro of the other puzzle is on the shelf");

    let expected = |state: &Snapshot| -> Vec<Value> {
        let moves = |reference: &Value| {
            let of = |(name, _, _): &&(String, u64, Vec<i64>)| at(reference, "record") == &text(name);
            words.iter().find(of).is_some_and(|(_, version, word)| {
                assert_eq!(at(reference, "version"), &int(*version));
                stands(&after(state, word), &[piece]) != stands(state, &[piece])
            })
        };
        shelf.iter().filter(|reference| moves(reference)).cloned().collect()
    };
    let named = |macros: &[Value]| -> Vec<String> {
        macros.iter().map(|one| at(one, "record").as_str().expect("a name")["macro/".len()..].to_owned()).collect()
    };
    let here = run.whole(piece, Value::Null, 50);
    assert_eq!(rows(&here, "macros"), expected(&run.state()));
    let here = named(rows(&here, "macros"));
    for (name, listed) in
        [("zz first", true), ("Capital", true), ("around", true), ("only from there", false), ("changed", false)]
    {
        assert_eq!(here.contains(&name.to_owned()), listed, "{name} at the first place");
    }
    assert!(!here.contains(&"there and back".to_owned()) && !here.contains(&"of the menu".to_owned()));

    run.build(|built| built.commit(&recipe(&[first])));
    let there = run.whole(piece, Value::Null, 50);
    assert_eq!(rows(&there, "macros"), expected(&run.state()));
    let there = named(rows(&there, "macros"));
    assert!(there.contains(&"only from there".to_owned()) && there.contains(&"changed".to_owned()));

    // The page stays while the piece goes back and forth between the two places.
    for (way, listed) in [("undo", false), ("redo", true)] {
        run.step(way);
        let page = run.whole(piece, Value::Null, 50);
        assert_eq!(rows(&page, "macros"), expected(&run.state()), "after an {way}");
        assert_eq!(named(rows(&page, "macros")).contains(&"only from there".to_owned()), listed, "after an {way}");
    }

    // A macro that is saved while the page is there, and one saved again.
    save("changed", json::object([("recipe", recipe(&[first, -first]))]));
    save("new", json::object([("recipe", recipe(&[away]))]));
    let now = named(rows(&run.whole(piece, Value::Null, 50), "macros"));
    assert!(!now.contains(&"changed".to_owned()) && now.contains(&"new".to_owned()), "{now:?}");
    assert!(now.is_sorted(), "the order of the shelf");
}

// ----- the filters and the sets

/// The page names the filters whose rules select the place of the piece now, and the sets and the blocks that hold the
/// piece or its place.
#[test]
fn a_page_names_the_filters_and_the_sets_that_hold_the_piece() {
    let run = Run::new("filters");
    let caps = caps(3);
    let pieces = watched(&caps);
    let turned = after(&kernel().solved(), &[2 * caps[0] as i64 + 2]);
    let place = stands(&turned, &pieces)[0].place.expect("a place");
    assert_ne!(place, pieces[0]);
    run.build(|built| {
        built.set("pieces", "identity", &[pieces[0], pieces[2]]);
        built.set("places", "position", &[place, pieces[1]]);
        built.set("Zero", "identity", &[]);
        built.set("all", "position", &(0..PIECES as u32).collect::<Vec<_>>());
    });
    let filters = || {
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_filters(run.host) });
        run.answer()
    };
    let prepare = |rule: &str| {
        let request = json::object([("text", text(rule))]).canonical();
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_filter_prepare(run.host, request.as_ptr(), request.len()) });
        let prepared = run.answer();
        assert_eq!(at(&prepared, "refused"), &Value::Null, "{}", prepared.canonical());
        let args = [
            ("predicate", at(&prepared, "candidate/predicate").clone()),
            ("revision", at(&prepared, "revision").clone()),
        ];
        run.done("filter.preview", &json::object(args));
        at(&rows(&filters(), "previews")[0], "preview").clone()
    };
    let rules = [
        ("cell", "cell(C3)"),
        ("away", "unsolved"),
        ("of the set", r#"set("pieces")"#),
        ("Places", r#"set("places") | O30"#),
    ];
    for (name, rule) in rules {
        run.done("filter.apply", &json::object([("preview", prepare(rule))]));
        let predicate = at(&filters(), "applied/filter/predicate").clone();
        run.done("filter.save", &json::object([("predicate", predicate), ("name", text(name))]));
    }

    let in_block = [place, pieces[2]];
    let block = [("positions", list(in_block.map(int))), ("mode", text("position"))];
    run.done("block.add_home", &json::object(block));

    let check = |when: &str| {
        let state = run.state();
        let masks: Vec<(&str, Vec<u8>)> = rules
            .iter()
            .map(|(name, rule)| {
                let (mut mask, mut revision) = (vec![0; PIECES], 0);
                let of = json::object([("preview", prepare(rule))]);
                let request = json::object([("of", of), ("set", text("matched"))]).canonical();
                // SAFETY: a live handle, readable bytes and writable outputs.
                run.ok(unsafe {
                    let (count, mask) = (PIECES as u32, mask.as_mut_ptr());
                    m6h_filter_mask(run.host, request.as_ptr(), request.len(), mask, count, &mut revision)
                });
                (*name, mask)
            })
            .collect();
        let mut held = BTreeSet::new();
        for (piece, stand) in pieces.iter().zip(stands(&state, &pieces)) {
            let place = stand.place.expect("a place");
            let page = run.whole(*piece, Value::Null, 50);
            // The mask has a byte for each piece.
            let mut names: Vec<&str> =
                masks.iter().filter(|(_, mask)| mask[*piece as usize] & 3 != 0).map(|(name, _)| *name).collect();
            names.sort_unstable();
            held.extend(names.iter().copied());
            assert_eq!(rows(&page, "filters"), names.into_iter().map(text).collect::<Vec<_>>(), "{when}: {piece}");
            let mut groups = Vec::new();
            groups.extend([*piece, place].iter().any(|of| in_block.contains(of)).then_some("block/home"));
            groups.push("set/all");
            groups.extend([pieces[0], pieces[2]].contains(piece).then_some("set/pieces"));
            groups.extend([self::place(&turned, pieces[0]), pieces[1]].contains(&place).then_some("set/places"));
            assert_eq!(rows(&page, "groups"), groups.into_iter().map(text).collect::<Vec<_>>(), "{when}: {piece}");
        }
        held
    };
    check("solved");
    run.build(|built| built.commit(&recipe(&[2 * caps[0] as i64 + 2])));
    let held = check("turned");
    assert_eq!(
        held.into_iter().collect::<Vec<_>>(),
        ["Places", "away", "cell", "of the set"],
        "the test sees each of these"
    );
    run.step("undo");
    check("back");
}

fn place(state: &Snapshot, piece: u32) -> u32 {
    stands(state, &[piece])[0].place.expect("a place")
}

// ----- never 2

/// With Jumble on a piece may stand on no place: the page says null for it, and for the lists that the retained puzzle
/// alone has.
#[test]
fn a_place_that_is_not_known_is_told_as_none() {
    let run = Run::new("jumble");
    let (tables, first) = (levels::tables(exact()).expect("the tables"), 57usize);
    run.build(|built| {
        built.keep("a turn", json::object([("recipe", recipe(&[2 * first as i64 + 2]))]));
        built.commit(&recipe(&[2 * first as i64 + 2, 1]));
    });
    let members = exact().model.cap_members(first);
    let pieces: Vec<u32> = (0..12).map(|n| members[n * (members.len() / 12)]).chain([0]).collect();
    let mut walk = Walk::new(pieces.clone());
    walk.step(run.newest(), stands(&run.state(), &pieces));
    run.agrees(&walk, "before Jumble");

    run.cross("jumble.on");
    let stand = |run: &Run| -> Vec<Stand> {
        let Head::Jumbled(_, state) = run.turns().head().expect("a head") else { panic!("Jumble is off") };
        let stand = |&piece: &u32| match state.pose_of(piece as usize).kidx() {
            // A test names an unknown pose by its text, so that two of them are never taken for one.
            None => {
                let named = format!("{:?}", state.pose_of(piece as usize));
                Stand { place: None, turned: named.bytes().map(i64::from).collect() }
            }
            Some(pose) => {
                let slots = tables.piece_slots(exact(), piece as usize, pose).expect("slots");
                Stand {
                    place: Some(tables.image(exact(), piece as usize, pose)),
                    turned: slots.into_iter().map(i64::from).collect(),
                }
            }
        };
        pieces.iter().map(stand).collect()
    };
    let turn = |walk: &mut Walk, cap: u32, item: u64| {
        run.turns().twist_letter(cap, item).expect("a turn");
        walk.step(run.newest(), stand(&run));
    };
    // The crossing is no step, but a step back leads over it.
    walk.goes(walk.line.clone());
    turn(&mut walk, first as u32, 17);
    let off = walk.states.last().unwrap().iter().filter(|stand| stand.place.is_none()).count();
    assert!(off >= 5, "only {off} of the pieces are off the lattice");
    run.agrees(&walk, "off the lattice");
    for &piece in &pieces {
        let page = run.whole(piece, Value::Null, 50);
        assert_eq!([at(&page, "macros"), at(&page, "filters")], [&Value::Null; 2], "piece {piece}");
        assert_eq!(rows(&page, "groups"), []);
    }
    turn(&mut walk, first as u32, 3);
    run.agrees(&walk, "turned again there");
    // Several turns in one step, one of them at a cap that shares no piece with the first.
    let apart = (0..CAPS).find(|&cap| members.iter().all(|&piece| !exact().model.in_sig(piece as usize, cap)));
    run.jumble_word(&[(first as u32, 17), (apart.expect("a cap apart") as u32, 5), (first as u32, 8)]);
    walk.step(run.newest(), stand(&run));
    assert!(walk.states.last().unwrap().iter().any(|stand| stand.place.is_none()));
    run.agrees(&walk, "a word there");
    for _ in 0..3 {
        run.step("undo");
        walk.back();
    }
    run.agrees(&walk, "back on the lattice");
    run.cross("jumble.off");
    walk.goes(walk.line.clone());
    run.agrees(&walk, "Jumble off");
    let page = run.whole(members[0], Value::Null, 50);
    assert!(at(&page, "macros").as_array().is_some() && at(&page, "filters").as_array().is_some());
    run.close();
    run.lifecycle("session.resume", &[]);
    run.agrees(&walk, "opened again");
}

// ----- what one step moved

/// `history.moved` through the C interface: the pieces that one turn carried, also once it was taken back and after another
/// opening. Its content is in `src/readings/tests/moved.rs`.
#[test]
fn what_a_step_moved_is_read_from_the_open_solve() {
    let run = Run::new("moved");
    let request = |entry: u64| json::object([("read", text("history.moved")), ("entry", int(entry))]);
    let answer = |entry: u64| {
        let ready = || Some(run.value(&request(entry))).filter(|value| value.get("pending").is_none());
        let mut value = run.until("what a step moved", ready);
        // Where the pieces are now changes with the state, and nothing else does.
        let Value::Object(fields) = &mut value else { panic!("no object") };
        assert!(fields.remove("stands").is_some_and(|stands| stands.as_str().is_some()));
        value
    };
    run.press("KeyJ");
    let entry = run.newest();
    let all: Vec<u32> = (0..PIECES as u32).collect();
    let (home, now) = (stands(&kernel().solved(), &all), stands(&run.state(), &all));
    let moved = home.iter().zip(&now).filter(|(home, now)| home != now).count();
    let first = answer(entry);
    assert!(moved > 0);
    assert_eq!((at(&first, "entry"), at(&first, "count")), (&int(entry), &int(moved)));
    run.step("undo");
    assert_eq!(answer(entry), first);
    run.close();
    run.lifecycle("session.resume", &[]);
    assert_eq!(answer(entry), first);
}

// ----- the form of a request

/// A request of another form is refused and has no value.
#[test]
fn a_request_of_another_form_is_refused() {
    let run = Run::new("form");
    let good = request(7, Value::Null, 50);
    assert_eq!(rows(&run.whole(7, Value::Null, 50), "steps"), []);
    assert_eq!(rows(&run.whole(PIECES as u32 - 1, int(1), 1), "steps"), []);
    let with = |name: &str, value: Option<Value>| {
        let Value::Object(mut fields) = good.clone() else { unreachable!() };
        fields.remove(name);
        fields.extend(value.map(|value| (name.to_owned(), value)));
        Value::Object(fields)
    };
    let bad = [
        with("piece", None),
        with("before", None),
        with("limit", None),
        with("piece", Some(int(PIECES))),
        with("piece", Some(int(-1))),
        with("piece", Some(text("7"))),
        with("piece", Some(Value::Null)),
        with("before", Some(int(-1))),
        with("before", Some(text("1"))),
        with("limit", Some(int(0))),
        with("limit", Some(int(201))),
        with("at", Some(Value::Null)),
    ];
    for request in bad {
        let answer = run.read(&request);
        assert_eq!(at(&answer, "refused/code"), &text("KN5:input.argument_form"), "{}", request.canonical());
        assert_eq!(at(&answer, "value"), &Value::Null);
    }
}

// ----- never 5

/// What an answer takes on the frame thread, the first ones included, at a long journal with a shelf of long macros. Run it
/// in a release build: `cargo test --release --test piece -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured_answers() {
    let run = Run::new("measured");
    let caps = caps(6);
    let mut walk = Walk::new(watched(&caps));
    run.build(|built| {
        long_walk(built, &mut walk, &caps, 300);
        let word = |seed: u64, length: usize| -> Vec<i64> {
            let mut dice = Dice(seed);
            (0..length).map(|_| (2 * caps[dice.below(caps.len())] + 1 + dice.below(2)) as i64).collect()
        };
        for n in 0..1000 {
            built.keep(&format!("m{n:04}"), json::object([("recipe", recipe(&word(n, 40)))]));
        }
        built.keep("long", json::object([("recipe", recipe(&word(1, 100_000)))]));
        let all: Vec<u32> = (0..PIECES as u32).collect();
        for n in 0..4 {
            built.set(&format!("whole {n}"), "position", &all);
        }
    });
    let mut longest = Duration::ZERO;
    let mut answer = |piece: u32, what: &str| {
        let (start, mut asked) = (Instant::now(), 0);
        let mut here = Duration::ZERO;
        loop {
            let request = request(piece, Value::Null, 200).canonical();
            let asks = Instant::now();
            // SAFETY: a live handle and readable bytes.
            let code = unsafe { m6h_solve_read(run.host, request.as_ptr(), request.len()) };
            here = here.max(asks.elapsed());
            run.ok(code);
            asked += 1;
            if rows(at(&run.answer(), "value"), "pending").is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("{what}: the longest of {asked} answers {here:?}, whole after {:?}", start.elapsed());
        longest = longest.max(here);
    };
    let pieces = walk.pieces.clone();
    for (n, &piece) in pieces.iter().enumerate() {
        answer(piece, &format!("piece {n}"));
    }
    for n in 0..20 {
        run.press(if n % 2 == 0 { "KeyJ" } else { "KeyK" });
        answer(pieces[0], &format!("after turn {n}"));
    }
    println!("the longest answer: {longest:?}");
    assert!(cfg!(debug_assertions) || longest < Duration::from_millis(2), "an answer held the frame for {longest:?}");
}
