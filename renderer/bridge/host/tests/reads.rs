//! K2 P7-06: the repair list and the shared tables on the worker of the Jumble reads, through the host's C interface over
//! the fake core. Headless evidence: nothing here speaks of a real display.
//!
//! A test holds the worker where it wants it, so nothing depends on how fast either side is: a call of the host's that
//! waited for the worker would never return.
mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use c600_command::{code, REPAIR_LIST_ROW};
use c600_jumble::observe::cuts::{release_check, repair_list};
use c600_jumble::observe::table_builds;
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_shell_host::reads::ReadStep;
use c600_shell_host::results::{m6h_job_cancel, m6h_job_result, m6h_jobs, m6h_receipts, M6H_JOB_SESSION};
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

/// The two caps that are misaligned after the first two turns of the journal; they meet, so each list has 59 pairs.
const CAPS: [i64; 2] = [57, 86];
const PAIRS: i64 = 59;
const MIDDLE: u64 = 9;
/// A cap and an item of its menu, as the cut slice is let go.
type Slice = (u32, u64);
/// Two turns at one cap that can turn after the first two of the journal, and one at another cap.
const SLICES: [Slice; 3] = [(57, 3), (57, 13), (86, 13)];
/// The look at which a test holds a release check in its middle.
const LOOK: u64 = 40;

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture() -> PathBuf {
    checkout().join("research/jumbling/fixtures/wj-I_a.json")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).expect("the model"))).clone()
}

/// The tests' own model, whose tables they build themselves.
fn exact() -> Arc<Exact> {
    static EXACT: OnceLock<Arc<Exact>> = OnceLock::new();
    EXACT.get_or_init(|| Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"))).clone()
}

fn journal() -> &'static Value {
    static JOURNAL: OnceLock<Value> = OnceLock::new();
    JOURNAL.get_or_init(|| json::parse(&std::fs::read(fixture()).expect("the fixture")).expect("the fixture is JSON"))
}

fn member<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(value, |at, key| at.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", at.canonical())))
}

fn number(value: &Value, path: &[&str]) -> i64 {
    member(value, path).as_i64().unwrap_or_else(|| panic!("no number at {path:?} in {}", value.canonical()))
}

fn word<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    member(value, &[key]).as_str()
}

fn menu() -> Menu {
    Menu::from_record(&exact(), member(journal(), &["menu"])).expect("the pinned menu")
}

/// The first `n` twists of the fixture's journal, which are admissible from solved.
fn twists(n: usize) -> Vec<Twist> {
    let records = member(journal(), &["journal", "records"]).as_array().unwrap();
    records[..n].iter().map(|record| Twist::from_record(&exact(), record).unwrap()).collect()
}

/// `twist` as a letter of the pinned menu.
fn letter(twist: &Twist) -> Value {
    let items = menu().for_cap(&exact(), twist.grip).unwrap();
    let item = items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the menu");
    menu_letter(twist.grip as u32, item as u64)
}

/// Item `item` at cap `cap` as a letter of the pinned menu.
fn menu_letter(cap: u32, item: u64) -> Value {
    // The digests of the pinned I_a menu's set and order.
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
    let binding = Binding {
        request: menu_request(&set, &order, item),
        cap,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set, order }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").unwrap();
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

fn letters(word: &[Twist]) -> Value {
    json::object([("letters", Value::Array(word.iter().map(letter).collect()))])
}

/// The state after the first `n` twists of the journal.
fn kernel_state(n: usize) -> State {
    let mut state = State::new(Some(Arc::new(menu())));
    for twist in twists(n) {
        assert_eq!(state.apply(&exact(), &twist, None, &[]).unwrap().status, Status::Admissible);
    }
    state
}

/// The kernel's whole list at `cap` after the first `n` twists of the journal.
fn kernel_list(n: usize, cap: i64) -> Value {
    repair_list(&exact(), &kernel_state(n), cap, None, None, None).expect("no engine error")
}

/// Item `item` of the pinned menu at cap `cap`.
fn menu_item(cap: u32, item: u64) -> Twist {
    static MENU: OnceLock<Menu> = OnceLock::new();
    MENU.get_or_init(menu).item_at(&exact(), cap as usize, item as usize).expect("an item of the menu")
}

/// The kernel's own check of the slice that is let go as `slice`, after the first `n` twists of the journal.
fn kernel_check(n: usize, slice: Slice) -> Value {
    let twist = menu_item(slice.0, slice.1);
    let cap = i64::from(slice.0);
    release_check(&exact(), &kernel_state(n), &([cap, slice.1 as i64], twist), Some(cap), None)
        .expect("no engine error")
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: PathBuf,
}

impl Run {
    /// A host with `puzzle`'s session open over the model `exact`, before anything was pumped.
    fn over(puzzle: Puzzle, exact: Arc<Exact>) -> Run {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("p7w-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&folder);
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let (table, assets) = (functions(), checkout().join("assets").to_str().expect("a UTF-8 path").to_owned());
        let mut host = ptr::null_mut();
        // SAFETY: the shim outlives the host, and all bytes and outputs are live.
        unsafe { assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK) };
        let run = Run { shim, host, folder };
        run.next_session(puzzle, exact, "first");
        run
    }

    /// Jumble on after the first `n` turns of the journal.
    fn after(n: usize) -> Run {
        let run = Run::over(Puzzle::JumbleOn, exact());
        run.play(n);
        run
    }

    fn play(&self, n: usize) {
        for twist in twists(n) {
            self.turn(&twist);
        }
        self.install();
    }

    fn next_session(&self, puzzle: Puzzle, exact: Arc<Exact>, name: &str) {
        let (folder, menu) = (self.folder.join(name), fixture());
        // SAFETY: a live handle between two calls.
        let host = unsafe { &mut *self.host };
        let gate = host.gate().expect("the kernel check");
        let opening = Opening {
            kernel: kernel(),
            exact: Box::new(|| Ok(exact)),
            folder: &folder,
            menu_file: &menu,
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let turns = Turns::create(opening, puzzle).expect("a new session");
        host.start_session(turns, &folder).expect("the new session is the host's");
    }

    fn text(&self, read: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a null buffer only asks for the size, and the buffer then holds it.
        unsafe {
            read(self.host, ptr::null_mut(), 0, &mut size);
            let mut buffer = vec![0u8; size as usize];
            assert_eq!(read(self.host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
            buffer.pop();
            String::from_utf8(buffer).expect("UTF-8")
        }
    }

    fn answer(&self) -> Value {
        json::parse(self.text(m6h_answer).as_bytes()).expect("the answer is JSON")
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.text(m6h_last_error));
    }

    fn pump(&self) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_pump(self.host) });
    }

    /// Lets the core finish its work and the host install what waits for it.
    fn install(&self) {
        self.pump();
        // SAFETY: the host uses the shim only inside its calls.
        unsafe { &mut (*self.shim).fake }.complete();
        self.pump();
    }

    /// Invokes `row`; its receipt.
    fn invoke(&self, row: &str, args: &Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.answer()
    }

    /// The revision of the head, as a row names it.
    fn revision(&self) -> Value {
        // SAFETY: a live handle and no place for the newest number.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        let answer = self.answer();
        let receipts = member(&answer, &["receipts"]).as_array().expect("receipts");
        member(receipts.last().expect("the opening's receipt"), &["after"]).clone()
    }

    fn turn(&self, twist: &Twist) {
        self.commit(letter(twist));
    }

    fn commit(&self, letter: Value) {
        let Value::Object(mut args) = letter else { panic!("a letter is an object") };
        args.insert("revision".to_owned(), self.revision());
        let receipt = self.invoke("jumble.twist.menu", &Value::Object(args));
        assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("committed"), "{}", receipt.canonical());
    }

    fn cross(&self, row: &str) {
        let receipt = self.invoke(row, &json::object([("revision", self.revision())]));
        assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("committed"), "{}", receipt.canonical());
    }

    /// Asks for the list at `cap`; the receipt of the running job.
    fn ask(&self, cap: i64) -> Value {
        let args = [("snapshot", self.revision()), ("cap", Value::Int(cap)), ("max_chunk", Value::Int(8))];
        let receipt = self.invoke(REPAIR_LIST_ROW, &json::object(args));
        assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("running"), "{}", receipt.canonical());
        receipt
    }

    fn head(&self) -> String {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_state_digest(self.host) });
        word(&self.answer(), "digest").unwrap().to_owned()
    }

    /// Presses and releases `chord`; what the press did.
    fn press(&self, chord: &str) -> u32 {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable chord bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        key.press
    }

    /// Posts `chord` for the key thread and does `meanwhile` until its answer is there; what the press did.
    fn post(&self, chord: &str, meanwhile: impl Fn()) -> u32 {
        let (mut ticket, mut answer) = (0, M6hKeyAnswer::default());
        // SAFETY: a live handle, readable chord bytes and writable outputs.
        unsafe {
            self.ok(m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket));
            while answer.ticket != ticket {
                std::thread::yield_now();
                meanwhile();
                self.ok(m6h_key_poll(self.host, &mut answer));
            }
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        self.ok(answer.code);
        answer.press
    }

    /// The live lists, as the window reads them.
    fn lists(&self) -> Vec<Value> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_jobs(self.host) });
        let answer = self.answer();
        let jobs = member(&answer, &["jobs"]).as_array().expect("jobs");
        jobs.iter().filter(|job| word(job, "row") == Some(REPAIR_LIST_ROW)).cloned().collect()
    }

    /// Pumps until no list is computed any more.
    fn computed(&self) {
        while !self.lists().is_empty() {
            std::thread::yield_now();
            self.pump();
        }
    }

    /// The host's receipt of the end of the command that `sent` started.
    #[track_caller]
    fn ended(&self, sent: &Value) -> Value {
        self.receipt(sent).expect("the command's receipt")
    }

    /// The newest receipt of the command that `sent` started, once it has one of its end.
    fn receipt(&self, sent: &Value) -> Option<Value> {
        // SAFETY: a live handle and no place for the newest number.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        let answer = self.answer();
        let receipts = member(&answer, &["receipts"]).as_array().expect("receipts");
        let of = |receipt: &&Value| word(receipt, "command") == word(sent, "command");
        receipts.iter().rev().find(of).cloned()
    }

    /// The typed result of the command that `sent` started.
    fn result(&self, sent: &Value) -> Value {
        let [command, request] = ["command", "request"].map(|key| word(sent, key).unwrap());
        let (at, len) = (command.as_ptr(), command.len());
        // SAFETY: readable bytes, and a null digest has no length.
        self.ok(unsafe { m6h_job_result(self.host, at, len, request.as_ptr(), request.len(), ptr::null(), 0) });
        self.answer()
    }

    /// The list that `sent` asked for, without the layer's statement, and whether it is stale.
    fn list(&self, sent: &Value) -> (Value, bool) {
        let result = self.result(sent);
        assert_eq!(word(&result, "type"), Some("repair_list"), "{}", result.canonical());
        let Value::Object(mut list) = member(&result, &["value"]).clone() else { panic!("a list is an object") };
        assert!(list.remove("statement").is_some());
        (Value::Object(list), member(&result, &["stale"]) == &Value::Bool(true))
    }

    /// Stops job `sent` through the jobs' own export; whether it ended.
    fn cancel(&self, sent: &Value) -> bool {
        let mut ended = 0;
        let job = number(sent, &["job"]) as u64;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_job_cancel(self.host, M6H_JOB_SESSION, job, &mut ended) });
        ended == 1
    }

    fn preview(&self, word: &[Twist]) -> Value {
        self.invoke("operation.preview", &json::object([("draft", letters(word))]))
    }

    /// The engine revision that the display has adopted, after an [`Run::install`].
    fn at(&self) -> u64 {
        let mut row = (vec![0f32; 8], 0f32, vec![0u8; 177_840], 0u32, 0u64);
        let (plane, moving) = (row.0.as_mut_ptr(), row.2.as_mut_ptr());
        // SAFETY: a live handle and writable outputs.
        self.ok(unsafe { m6h_twist_transform(self.host, 57, 3, plane, &mut row.1, moving, &mut row.3, &mut row.4) });
        row.4
    }

    /// What the window reads in a frame after the slice was let go as `slice` at revision `at`: the check once it is
    /// known, `None` while it is pending, or the code of the refusal.
    fn poll(&self, at: u64, slice: Slice) -> Result<Option<Value>, i32> {
        // SAFETY: a live handle.
        match unsafe { m6h_slice_check(self.host, at, slice.0, slice.1) } {
            M6H_OK => Ok(Some(self.answer()).filter(|answer| word(answer, "status") != Some("pending"))),
            code => Err(code),
        }
    }

    /// The slice is let go: the first answer is always that it is pending.
    #[track_caller]
    fn let_go(&self, at: u64, slice: Slice) {
        assert_eq!(self.poll(at, slice), Ok(None), "{slice:?} waited for its check");
    }

    /// Reads as the window does, frame by frame, until the check of `slice` ends.
    fn checked(&self, at: u64, slice: Slice) -> Result<Value, i32> {
        let asked = Instant::now();
        loop {
            if let Some(check) = self.poll(at, slice)? {
                return Ok(check);
            }
            assert!(asked.elapsed() < Duration::from_secs(120), "{slice:?} is left without an answer");
            std::thread::yield_now();
            self.pump();
        }
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) });
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Tells its channel when its thread ends.
struct Leaves(Sender<()>);

impl Drop for Leaves {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

thread_local! {
    static LEAVES: RefCell<Option<Leaves>> = const { RefCell::new(None) };
}

/// The test's hold on the worker of a session's Jumble reads: once armed, the worker stops at the next step that `holds`
/// names, until the test lets it go on. It keeps every step with its thread's name.
struct Hand {
    armed: Arc<AtomicBool>,
    reached: Receiver<()>,
    go: Sender<()>,
    left: Receiver<()>,
    steps: Arc<Mutex<Vec<(ReadStep, String)>>>,
    ran_out: Arc<AtomicBool>,
}

impl Drop for Hand {
    fn drop(&mut self) {
        clock::assert_held(&self.ran_out);
    }
}

impl Hand {
    fn on(run: &Run, holds: fn(ReadStep) -> bool) -> Hand {
        Hand::with(run, holds, || ())
    }

    /// [`Hand::on`], where the worker does `then` once it goes on.
    fn with(run: &Run, holds: fn(ReadStep) -> bool, then: fn()) -> Hand {
        let ((arrive, reached), (go, wait), (leave, left)) = (channel(), channel(), channel());
        let (armed, wait, steps) = (Arc::new(AtomicBool::new(false)), Mutex::new(wait), Arc::default());
        let (arms, seen): (_, Arc<Mutex<Vec<_>>>) = (Arc::clone(&armed), Arc::clone(&steps));
        let ran_out = Arc::new(AtomicBool::new(false));
        let late = Arc::clone(&ran_out);
        let watch = move |step: ReadStep| {
            LEAVES.with_borrow_mut(|leaves| _ = leaves.get_or_insert_with(|| Leaves(leave.clone())));
            seen.lock().unwrap().push((step, std::thread::current().name().unwrap_or_default().to_owned()));
            if holds(step) && arms.swap(false, Ordering::SeqCst) {
                let _ = arrive.send(());
                let _ = wait.lock().map(|wait| clock::hold(&wait, &late));
                then();
            }
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.host }.watch_reads(Arc::new(watch));
        Hand { armed, reached, go, left, steps, ran_out }
    }

    fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }

    /// Waits until the worker is held.
    fn held(&self) {
        clock::recv_before(&self.reached, "the worker comes to the step");
    }

    /// Asks for the list at `cap` and returns once the worker is held in it; the ask's receipt.
    fn hold(&self, run: &Run, cap: i64) -> Value {
        self.arm();
        let sent = run.ask(cap);
        self.held();
        sent
    }

    fn go(&self) {
        clock::assert_held(&self.ran_out);
        self.go.send(()).expect("the worker waits");
    }

    /// How many threads of the worker's have ended since the last call.
    fn left(&self) -> usize {
        self.left.try_iter().count()
    }

    fn count(&self, of: fn(ReadStep) -> bool) -> usize {
        self.steps.lock().unwrap().iter().filter(|(step, _)| of(*step)).count()
    }

    /// Lets the slice go as `slice` and returns once the worker is held in its check.
    #[track_caller]
    fn hold_check(&self, run: &Run, at: u64, slice: Slice) {
        self.arm();
        run.let_go(at, slice);
        self.held();
    }
}

fn at_tables(step: ReadStep) -> bool {
    step == ReadStep::Tables
}

fn at_start(step: ReadStep) -> bool {
    matches!(step, ReadStep::List(_))
}

fn at_middle(step: ReadStep) -> bool {
    matches!(step, ReadStep::Pairs(_, MIDDLE))
}

fn at_pairs(step: ReadStep) -> bool {
    matches!(step, ReadStep::Pairs(..))
}

fn at_end(step: ReadStep) -> bool {
    matches!(step, ReadStep::Done(_))
}

fn check_starts(step: ReadStep) -> bool {
    step == ReadStep::Check(0)
}

fn check_at_middle(step: ReadStep) -> bool {
    step == ReadStep::Check(LOOK)
}

fn check_ends(step: ReadStep) -> bool {
    step == ReadStep::Checked
}

fn check_looks(step: ReadStep) -> bool {
    matches!(step, ReadStep::Check(_))
}

/// What happens in the window while a list is computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    TurnKey,
    PostedTurnKey,
    Undo,
    Preview,
    LongPreview,
    SameCap,
    OtherCap,
    Cancel,
}

/// Never 1, 2 and 6: every call of the window's returns while the worker is held, before it reads anything, between two
/// pairs and before it answers. A turn, an undo and a cancel end the list with its receipt, and what the worker still
/// gives is nobody's; an ask at another cap takes its place, and one at the same cap has the same answer. The list that
/// arrives is the kernel's.
#[test]
fn the_window_goes_on_while_a_list_is_computed() {
    use Act::*;
    let whole = CAPS.map(|cap| kernel_list(2, cap));
    for (moment, holds) in [at_start, at_middle, at_end].into_iter().enumerate() {
        let run = Run::after(2);
        let hand = Hand::on(&run, holds);
        for act in [Nothing, TurnKey, PostedTurnKey, Undo, Preview, LongPreview, SameCap, OtherCap, Cancel] {
            let what = format!("{act:?} at moment {moment}");
            let head = run.head();
            let sent = hand.hold(&run, CAPS[0]);
            for _ in 0..3 {
                run.install();
            }
            let live = run.lists();
            assert_eq!(live.len(), 1, "{what}");
            assert_eq!(
                (number(&live[0], &["job"]), word(&live[0], "state")),
                (number(&sent, &["job"]), Some("running"))
            );
            let progress = match moment {
                0 => Value::Null,
                1 => json::object([("done", Value::Int(MIDDLE as i64)), ("total", Value::Int(PAIRS))]),
                _ => json::object([("done", Value::Int(PAIRS)), ("total", Value::Int(PAIRS))]),
            };
            assert_eq!(member(&live[0], &["progress"]), &progress, "{what}");

            let mut newer = None;
            match act {
                Nothing => {}
                TurnKey => assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED, "{what}"),
                PostedTurnKey => assert_eq!(run.post("KeyJ", || ()), M6H_PRESS_COMMITTED, "{what}"),
                Undo => assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER, "{what}"),
                Preview => {
                    let receipt = run.preview(&twists(3)[2..]);
                    assert_eq!(word(&run.ended(&receipt), "status"), Some("completed"), "{what}: in its call");
                }
                LongPreview => {
                    let receipt = run.preview(&twists(6)[2..]);
                    while !run.receipt(&receipt).is_some_and(|ended| word(&ended, "status") == Some("completed")) {
                        std::thread::yield_now();
                        run.pump();
                    }
                }
                SameCap => newer = Some((run.ask(CAPS[0]), 0)),
                OtherCap => newer = Some((run.ask(CAPS[1]), 1)),
                Cancel => assert!(run.cancel(&sent), "{what}"),
            }
            let survives = matches!(act, Nothing | Preview | LongPreview | SameCap);
            assert_eq!(run.head() != head, matches!(act, TurnKey | PostedTurnKey | Undo), "{what}");
            assert_eq!(run.lists().len(), usize::from(survives || act == OtherCap), "{what}: one list at most");
            if !survives {
                let ended = run.ended(&sent);
                let reason = match act {
                    Cancel => "KN7:cancelled.by_user",
                    OtherCap => "m6h:cancelled.superseded",
                    _ => "KN7:cancelled.revision_replaced",
                };
                assert_eq!(
                    (word(&ended, "outcome"), word(&ended, "code")),
                    (Some("cancelled"), Some(reason)),
                    "{what}"
                );
                assert_eq!(member(&ended, &["result"]), &Value::Null, "{what}");
            }
            hand.go();
            run.computed();

            for (sent, cap) in survives.then(|| (sent.clone(), 0)).into_iter().chain(newer) {
                assert_eq!(word(&run.ended(&sent), "status"), Some("completed"), "{what}");
                assert_eq!(run.list(&sent), (whole[cap].clone(), false), "{what}");
            }
            if !survives {
                assert_eq!(member(&run.ended(&sent), &["result"]), &Value::Null, "{what}: it stays nobody's");
            }
            match act {
                TurnKey | PostedTurnKey => assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER),
                Undo => run.turn(&twists(2)[1]),
                _ => {}
            }
            run.install();
            assert_eq!(run.head(), head, "{what}");
        }
        assert_eq!(hand.left(), 0, "one thread computes them all");
        run.close();
        assert_eq!(hand.left(), 1, "the close leaves no thread");
    }
}

/// Never 2 and 8: a session that ends, or makes way for another, takes its list with it, stops its worker inside the pair
/// and joins the thread. The next session gives its lists the same numbers and gets nothing of the old one's.
#[test]
fn a_session_that_ends_takes_the_list_with_it() {
    for holds in [at_start, at_middle, at_end] {
        for closes in [true, false] {
            let run = Run::after(2);
            let hand = Hand::on(&run, holds);
            let sent = hand.hold(&run, CAPS[0]);
            assert_eq!(hand.left(), 0);
            // The end of a session waits for its thread, so the thread has to go on now.
            hand.go();
            if closes {
                run.close();
                assert_eq!(hand.left(), 1, "the close leaves no thread");
                continue;
            }
            // SAFETY: a live handle between two calls.
            unsafe { &mut *run.host }.retire_session().expect("the session ends");
            assert_eq!(hand.left(), 1, "the switch leaves no thread");
            assert_eq!(word(&run.ended(&sent), "outcome"), Some("cancelled"));
            run.next_session(Puzzle::JumbleOn, exact(), "next");
            run.play(2);
            assert_eq!(run.lists(), []);
            let next = run.ask(CAPS[1]);
            assert_eq!(number(&next, &["job"]), number(&sent, &["job"]), "the numbers begin again");
            run.computed();
            assert_eq!(run.list(&next), (kernel_list(2, CAPS[1]), false));
        }
    }
}

/// Never 3 and 7: a search that panics fails that list alone, with the reason; so does a thread that is lost, and the next
/// list gets another one. The list that came before stays readable, and is not stale.
#[test]
fn a_worker_that_panics_fails_one_list() {
    let cases: [(fn(ReadStep) -> bool, _); 3] = [(at_start, true), (at_middle, true), (at_end, false)];
    for (holds, panicked) in cases {
        let run = Run::after(2);
        let first = run.ask(CAPS[0]);
        run.computed();
        let hand = Hand::with(&run, holds, || panic!("the test's own panic on the worker"));
        let sent = hand.hold(&run, CAPS[1]);
        hand.go();
        run.computed();
        let ended = run.ended(&sent);
        assert_eq!((word(&ended, "status"), word(&ended, "code")), (Some("failed"), Some(code::ENGINE_LOST)));
        let why = if panicked { "computation panicked" } else { "thread that computed the repair list ended" };
        assert!(word(&ended, "message").is_some_and(|message| message.contains(why)), "{}", ended.canonical());
        assert_eq!(member(&ended, &["result"]), &Value::Null);
        assert_eq!(hand.left(), usize::from(!panicked));
        assert_eq!(run.list(&first), (kernel_list(2, CAPS[0]), false));
        let next = run.ask(CAPS[1]);
        run.computed();
        assert_eq!(run.list(&next), (kernel_list(2, CAPS[1]), false));
        assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    }
}

/// Never 5, and the shared tables: they are built once, on the worker, as soon as Jumble is on, and the window goes on
/// meanwhile. A list that is asked for first waits there. Nothing but its row starts a list.
#[test]
fn the_tables_are_built_ahead_and_nothing_starts_a_list_by_itself() {
    // SAFETY: a live handle between two calls.
    let checks = |run: &Run, cap: u32| unsafe {
        let mut row = (vec![0f32; 8], 0f32, vec![0u8; 177_840], 0u32, 0u64);
        run.ok(m6h_twist_transform(
            run.host,
            cap,
            3,
            row.0.as_mut_ptr(),
            &mut row.1,
            row.2.as_mut_ptr(),
            &mut row.3,
            &mut row.4,
        ));
    };
    let model = Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"));
    let run = Run::over(Puzzle::JumbleOff, Arc::clone(&model));
    let hand = Hand::on(&run, at_tables);
    run.install();
    assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER);
    run.install();
    assert_eq!((hand.count(|_| true), table_builds(&model)), (0, 0), "Jumble is off");

    hand.arm();
    run.cross("jumble.on");
    hand.held();
    run.play(2);
    run.preview(&twists(3)[2..]);
    checks(&run, 57);
    run.install();
    assert_eq!((hand.count(at_tables), hand.count(at_start), table_builds(&model)), (1, 0, 0));
    let sent = run.ask(CAPS[0]);
    run.install();
    assert_eq!((run.lists().len(), hand.count(at_start)), (1, 0), "it waits on the worker");
    hand.go();
    run.computed();
    assert_eq!(run.list(&sent), (kernel_list(2, CAPS[0]), false));
    assert_eq!((hand.count(at_tables), hand.count(at_start), table_builds(&model)), (1, 1, 1));
    for (step, thread) in hand.steps.lock().unwrap().iter() {
        assert_eq!(thread, "c600-shell-reads", "{step:?}");
    }

    // A solve that opens with Jumble has them built without a question, and the next one of the model finds them.
    let model = Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"));
    let run = Run::over(Puzzle::JumbleOn, Arc::clone(&model));
    while table_builds(&model) == 0 {
        std::thread::yield_now();
        run.pump();
    }
    let next = Run::over(Puzzle::JumbleOn, Arc::clone(&model));
    next.play(2);
    assert_eq!((run.lists(), next.lists(), table_builds(&model)), (vec![], vec![], 1));
}

/// Never 7 and 8 for the tables: a build that panics, or that the session's end stops, leaves them to the next read.
#[test]
fn a_build_of_the_tables_that_ends_early_is_made_again() {
    for panics in [false, true] {
        let model = Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"));
        let run = Run::over(Puzzle::JumbleOff, Arc::clone(&model));
        let hand = match panics {
            true => Hand::with(&run, at_tables, || panic!("the test's own panic on the worker")),
            false => Hand::on(&run, at_tables),
        };
        hand.arm();
        run.cross("jumble.on");
        hand.held();
        if !panics {
            // The end waits for the thread, so another one lets it go on once the end has begun.
            let go = hand.go.clone();
            let later = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                go.send(()).expect("the worker waits");
            });
            run.close();
            later.join().expect("the other thread");
            assert_eq!((hand.left(), table_builds(&model)), (1, 0), "the build was stopped");
            continue;
        }
        hand.go();
        run.play(2);
        let sent = run.ask(CAPS[0]);
        run.computed();
        assert_eq!(run.list(&sent), (kernel_list(2, CAPS[0]), false));
        assert_eq!((hand.left(), table_builds(&model)), (0, 1));
    }
}

/// The release check, never 1, 2 and 3: every call of the window's returns while the worker is held, before the check
/// reads anything, in its middle and before it answers. What the window goes on to do ends the check of a head that is no
/// longer the present one, and the check that arrives is the kernel's of the state, the cap and the item that were asked.
/// A check moves nothing.
#[test]
fn the_window_goes_on_while_a_let_go_slice_is_checked() {
    use Act::*;
    let slice = SLICES[0];
    let whole = kernel_check(2, slice);
    for (moment, holds) in [check_starts, check_at_middle, check_ends].into_iter().enumerate() {
        let run = Run::after(2);
        let hand = Hand::on(&run, holds);
        for act in [Nothing, TurnKey, PostedTurnKey, Undo, Preview, LongPreview, OtherCap] {
            let what = format!("{act:?} at moment {moment}");
            let (head, at) = (run.head(), run.at());
            hand.hold_check(&run, at, slice);
            for _ in 0..3 {
                run.install();
                assert_eq!((run.at(), run.poll(at, slice)), (at, Ok(None)), "{what}: a frame and a drag");
            }
            let mut list = None;
            match act {
                TurnKey => assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED, "{what}"),
                PostedTurnKey => {
                    // While the key thread has the session, the window reads that nothing is known.
                    let meanwhile =
                        || assert!(matches!(run.poll(at, slice), Ok(None) | Err(M6H_E_UNAVAILABLE)), "{what}");
                    assert_eq!(run.post("KeyJ", meanwhile), M6H_PRESS_COMMITTED, "{what}");
                }
                Undo => assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER, "{what}"),
                Preview => drop(run.preview(&twists(3)[2..])),
                LongPreview => drop(run.preview(&twists(6)[2..])),
                OtherCap => list = Some(run.ask(CAPS[1])),
                _ => {}
            }
            let moved = matches!(act, TurnKey | PostedTurnKey | Undo);
            assert_eq!(run.head() != head, moved, "{what}");
            if moved {
                // Before the display shows the new head and after it.
                assert_eq!(run.poll(at, slice), Err(M6H_E_UNAVAILABLE), "{what}");
                run.install();
                assert_eq!(run.poll(at, slice), Err(M6H_E_UNAVAILABLE), "{what}");
            } else {
                assert_eq!(run.poll(at, slice), Ok(None), "{what}");
            }
            hand.go();
            if moved {
                // The same turn at the new head has its own check, and the old one went no further.
                let next = run.checked(run.at(), slice).expect("a check");
                assert_eq!(word(&next, "start_digest"), Some(run.head().as_str()), "{what}");
                assert!(act != Undo || next == kernel_check(1, slice), "{what}");
                assert_eq!(hand.count(check_ends), if moment < 2 { 1 } else { 2 }, "{what}");
            } else {
                assert_eq!(run.checked(at, slice), Ok(whole.clone()), "{what}");
                assert_eq!(run.poll(at, slice), Ok(Some(whole.clone())), "{what}: it is known now");
                assert_eq!(hand.count(check_ends), 1, "{what}: one check for all the questions");
                // Another turn makes the next round's check a new one.
                run.checked(at, SLICES[1]).expect("a check");
            }
            hand.steps.lock().unwrap().clear();
            list.into_iter().for_each(|sent| assert!(run.cancel(&sent), "{what}"));
            match act {
                TurnKey | PostedTurnKey => assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER),
                Undo => run.turn(&twists(2)[1]),
                _ => {}
            }
            run.install();
            assert_eq!(run.head(), head, "{what}");
        }
        assert_eq!(hand.left(), 0, "one thread checks them all");
        run.close();
        assert_eq!(hand.left(), 2, "the close leaves neither this thread nor the lists'");
    }
}

/// Never 2 and 5: the newest slice that is let go wins. The older check stops at its next look, wherever it is, and gives
/// nothing; the newer one is of its own cap and item. The older turn, let go again, is checked again.
#[test]
fn the_newest_slice_wins() {
    for holds in [check_starts, check_at_middle, check_ends] {
        let run = Run::after(2);
        let (hand, at) = (Hand::on(&run, holds), run.at());
        for (older, newer) in [(SLICES[0], SLICES[1]), (SLICES[1], SLICES[2]), (SLICES[2], SLICES[0])] {
            hand.hold_check(&run, at, older);
            run.let_go(at, newer);
            let looks = hand.count(check_looks);
            hand.steps.lock().unwrap().clear();
            hand.go();
            assert_eq!(run.checked(at, newer), Ok(kernel_check(2, newer)));
            let steps = hand.steps.lock().unwrap().clone();
            assert_eq!(steps[0].0, ReadStep::Check(0), "after {looks} looks the older check made another");
            assert!(steps.iter().all(|(_, thread)| thread == "c600-shell-checks"));
            assert_eq!(hand.count(check_ends), 1, "the older check went on to its end");
            assert_eq!(run.checked(at, older), Ok(kernel_check(2, older)));
        }
        assert_eq!(hand.left(), 0);
    }
}

/// Never 1 and 2: the end of a session does not wait until its check is done, whether it closes or makes way for another
/// solve: the check makes no further look. The next solve gets nothing of it, although its numbers begin again.
#[test]
fn a_session_that_ends_stops_the_release_check() {
    for holds in [check_starts, check_at_middle] {
        for closes in [true, false] {
            let run = Run::after(2);
            let (hand, at) = (Hand::on(&run, holds), run.at());
            hand.hold_check(&run, at, SLICES[0]);
            let looks = hand.count(check_looks);
            // The end joins the thread, so another one lets it go on once the end has begun.
            let go = hand.go.clone();
            let later = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                go.send(()).expect("the worker waits");
            });
            if closes {
                run.close();
            } else {
                // SAFETY: a live handle between two calls.
                unsafe { &mut *run.host }.retire_session().expect("the session ends");
            }
            later.join().expect("the other thread");
            assert_eq!((hand.count(check_looks), hand.count(check_ends)), (looks, 0), "the end waited for the check");
            assert_eq!(hand.left(), 1, "the end leaves no thread");
            assert!(run.poll(at, SLICES[0]).is_err(), "a check without a solve");
            if !closes {
                run.next_session(Puzzle::JumbleOn, exact(), "next");
                run.play(1);
                run.let_go(run.at(), SLICES[0]);
                assert_eq!(run.checked(run.at(), SLICES[0]), Ok(kernel_check(1, SLICES[0])));
            }
        }
    }
}

/// Never 4: a check that panics, or whose thread is lost, is a failure that is told once, never a check; the next slice
/// that is let go as the same turn is checked, and the session goes on.
#[test]
fn a_release_check_that_fails_is_no_yes() {
    let cases: [(fn(ReadStep) -> bool, _); 3] = [(check_starts, true), (check_at_middle, true), (check_ends, false)];
    for (holds, panicked) in cases {
        let run = Run::after(2);
        let (hand, at) = (Hand::with(&run, holds, || panic!("the test's own panic on the worker")), run.at());
        hand.hold_check(&run, at, SLICES[0]);
        hand.go();
        assert_eq!(run.checked(at, SLICES[0]), Err(M6H_E_SESSION));
        let why = if panicked { "the turn's check panicked" } else { "the thread that checked the turn ended" };
        assert_eq!(run.text(m6h_last_error), why);
        assert_eq!(hand.left(), usize::from(!panicked));
        run.let_go(at, SLICES[0]);
        assert_eq!(run.checked(at, SLICES[0]), Ok(kernel_check(2, SLICES[0])));
        assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED);
    }
    // An item that the menu does not have.
    let run = Run::after(2);
    assert_eq!(run.checked(run.at(), (57, 60)), Err(M6H_E_SESSION));
}

/// Never 4: a turn whose cap is blocked is told as that, with every piece that crosses the cut, as the kernel counts them.
#[test]
fn a_blocked_turn_names_the_pieces_that_cross_its_cut() {
    let run = Run::after(2);
    let mut state = kernel_state(2);
    let cap =
        (0..600).find(|&cap| state.classify(&exact(), cap, false, true, None).unwrap().status() == Status::Blocked);
    let cap = cap.expect("a blocked cap");
    let crossing = state.straddler_set(&exact(), cap, None).expect("no engine error").pieces;
    assert!(!crossing.is_empty());
    let check = run.checked(run.at(), (cap as u32, 13)).expect("a check");
    assert_eq!(member(&check, &["admissible"]), &Value::Bool(false));
    assert_eq!(word(&check, "failing_status"), Some("blocked"));
    let pieces = crossing.iter().map(|&piece| Value::Int(i64::from(piece))).collect();
    assert_eq!(member(&check, &["blocked_by"]), &Value::Array(pieces));
}

/// Never 6: a repair list takes many times longer than a release check, and the check does not wait for it: the list is
/// held between two pairs while three checks begin, end and are read. Then the list goes on from there.
#[test]
fn a_running_list_does_not_delay_a_release_check() {
    let run = Run::after(2);
    let (hand, at) = (Hand::on(&run, at_middle), run.at());
    let sent = hand.hold(&run, CAPS[0]);
    let pairs = hand.count(at_pairs);
    for slice in SLICES {
        run.let_go(at, slice);
        assert_eq!(run.checked(at, slice), Ok(kernel_check(2, slice)));
    }
    assert_eq!((hand.count(at_pairs), run.lists().len()), (pairs, 1), "the list is still held");
    hand.go();
    run.computed();
    assert_eq!(run.list(&sent), (kernel_list(2, CAPS[0]), false));

    // A slice that is let go while the tables are still built waits for them off the frame thread.
    let model = Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"));
    let run = Run::over(Puzzle::JumbleOff, Arc::clone(&model));
    let hand = Hand::on(&run, at_tables);
    hand.arm();
    run.cross("jumble.on");
    hand.held();
    run.play(2);
    run.let_go(run.at(), SLICES[0]);
    hand.go();
    assert_eq!(run.checked(run.at(), SLICES[0]), Ok(kernel_check(2, SLICES[0])));
    assert_eq!(table_builds(&model), 1);
}

/// The longest pump and the longest `m6h_jobs` while a list runs, and how long a cancel, an ask at another cap, a turn and
/// a close take beside it, on the state after `C600_P7W_TURNS` turns of the journal (40 without it).
#[test]
#[ignore = "a measurement"]
fn the_frame_threads_longest_call_beside_a_list() {
    let turns = std::env::var("C600_P7W_TURNS").ok().and_then(|turns| turns.parse().ok()).unwrap_or(40);
    let run = Run::after(turns);
    let mut caps = Vec::new();
    for cap in twists(turns).iter().map(|twist| twist.grip as i64) {
        if caps.iter().any(|&(_, seen)| seen == cap) {
            continue;
        }
        let sent = run.ask(cap);
        while run.lists().first().is_some_and(|job| member(job, &["progress"]) == &Value::Null) {
            run.pump();
        }
        let pairs = run.lists().first().map_or(0, |job| number(job, &["progress", "total"]));
        run.cancel(&sent);
        caps.push((pairs, cap));
    }
    let (total, cap) = caps.into_iter().max().expect("a cap");
    assert!(total > 0, "a cap with a list");
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
    let timed = |work: &dyn Fn()| {
        let start = Instant::now();
        work();
        ms(start)
    };
    let args = [("snapshot", run.revision()), ("cap", Value::Int(cap)), ("max_chunk", Value::Int(8))];
    let (args, start) = (json::object(args), Instant::now());
    let sent = run.invoke(REPAIR_LIST_ROW, &args);
    let asked = ms(start);
    let (mut pumps, mut lists) = (Vec::new(), Vec::new());
    while run.receipt(&sent).is_none() {
        std::thread::sleep(Duration::from_millis(2));
        pumps.push(timed(&|| run.pump()));
        lists.push(timed(&|| drop(run.lists())));
    }
    let whole = ms(start);
    let read = timed(&|| drop(run.result(&sent)));
    let mut alone = Vec::new();
    for _ in 0..pumps.len() {
        std::thread::sleep(Duration::from_millis(2));
        alone.push(timed(&|| run.pump()));
        run.lists();
    }
    let longest = |times: &[f64]| times.iter().copied().fold(0.0, f64::max);
    let beside = |act: &dyn Fn()| {
        run.ask(cap);
        std::thread::sleep(Duration::from_millis(100));
        timed(act)
    };
    let cancel = beside(&|| drop(run.lists().iter().map(|job| run.cancel(job)).collect::<Vec<_>>()));
    let turn = beside(&|| assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER));
    let plain = timed(&|| assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER));
    let close = {
        run.ask(cap);
        std::thread::sleep(Duration::from_millis(100));
        // SAFETY: a live handle between two calls.
        timed(&|| unsafe { &mut *run.host }.retire_session().map(|_| ()).expect("the session ends"))
    };
    let mut sorted = pumps.clone();
    sorted.sort_by(f64::total_cmp);
    println!(
        "{turns} turns, cap {cap}, {total} pairs: whole {whole:.0} ms, ask {asked:.2}, {} pumps, median {:.2}, longest {:.2} (alone {:.2}), \
         landing {:.2}, result {read:.2}, m6h_jobs longest {:.2}, cancel {cancel:.2}, undo beside {turn:.2}, undo \
         alone {plain:.2}, session's end {close:.2}",
        pumps.len(),
        sorted[sorted.len() / 2],
        longest(&pumps),
        longest(&alone),
        pumps.last().unwrap(),
        longest(&lists),
    );
}

/// The longest call of the frame thread while a slice that was let go is checked, on the state `C600_P7A_STATE` of
/// `ej_words.json` (EJ8 without it): the question that starts the check, the questions after it and the pumps, then an undo
/// and the session's end beside a check, and a newer slice's whole check beside an older one.
#[test]
#[ignore = "a measurement"]
fn the_frame_threads_longest_call_beside_a_release_check() {
    let name = std::env::var("C600_P7A_STATE").unwrap_or_else(|_| "EJ8".to_owned());
    let words = std::fs::read(checkout().join("renderer/shell/k2_reference/ej_words.json")).expect("the words");
    let words = json::parse(&words).expect("the words are JSON");
    let mut states = member(&words, &["states"]).as_array().expect("states").iter();
    let made = states.find(|state| word(state, "name") == Some(&name)).expect("the state");
    let run = Run::over(Puzzle::JumbleOn, exact());
    let mut state = State::new(Some(Arc::new(menu())));
    for pair in member(made, &["word"]).as_array().expect("letters") {
        let pair = pair.as_array().expect("a cap and an item");
        let (cap, item) = (pair[0].as_i64().unwrap() as u32, pair[1].as_i64().unwrap() as u64);
        let turn = menu_item(cap, item);
        assert_eq!(state.apply(&exact(), &turn, None, &[]).unwrap().status, Status::Admissible);
        run.commit(menu_letter(cap, item));
    }
    run.install();
    assert_eq!(Some(run.head().as_str()), word(made, "state_digest"));
    let open = (0..600)
        .filter(|&cap| state.classify(&exact(), cap, false, true, None).unwrap().status() == Status::Admissible);
    let slices: Vec<Slice> = open.take(4).flat_map(|cap| [3, 13, 29].map(|item| (cap as u32, item))).collect();
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
    let timed = |work: &dyn Fn()| {
        let start = Instant::now();
        work();
        ms(start)
    };
    let longest = |times: &[f64]| times.iter().copied().fold(0.0, f64::max);
    let at = run.at();
    let (mut asked, mut polls, mut pumps, mut whole) = (vec![], vec![], vec![], vec![]);
    for &slice in &slices {
        let start = Instant::now();
        asked.push(timed(&|| run.let_go(at, slice)));
        loop {
            std::thread::sleep(Duration::from_millis(2));
            pumps.push(timed(&|| run.pump()));
            let (poll, known) = (Instant::now(), run.poll(at, slice).expect("a check").is_some());
            polls.push(ms(poll));
            if known {
                break;
            }
        }
        whole.push(ms(start));
    }
    let beside = |act: &dyn Fn()| {
        run.let_go(run.at(), slices[0]);
        std::thread::sleep(Duration::from_millis(100));
        timed(act)
    };
    let newer = beside(&|| {
        run.let_go(at, slices[1]);
        run.checked(at, slices[1]).expect("a check");
    });
    let undo = beside(&|| assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER));
    run.install();
    let alone = timed(&|| assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER));
    run.install();
    // SAFETY: a live handle between two calls.
    let end = beside(&|| unsafe { &mut *run.host }.retire_session().map(|_| ()).expect("the session ends"));
    whole.sort_by(f64::total_cmp);
    println!(
        "{name}: {} checks, longest {:.0} ms, median {:.0}; the question that starts one, longest {:.2}; {} more questions, longest {:.2}; \
         {} pumps, longest {:.2}; a newer check beside an older one, whole {newer:.0}; undo beside {undo:.2}, undo alone {alone:.2}; \
         the session's end beside {end:.2}",
        whole.len(),
        longest(&whole),
        whole[whole.len() / 2],
        longest(&asked),
        polls.len(),
        longest(&polls),
        pumps.len(),
        longest(&pumps),
    );
}
