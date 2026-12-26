//! K2 P7-06: the repair list and the shared tables on the worker of the Jumble reads, through the host's C interface over
//! the fake core. Headless evidence: nothing here speaks of a real display.
//!
//! A test holds the worker where it wants it, so nothing depends on how fast either side is: a call of the host's that
//! waited for the worker would never return.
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
use c600_jumble::observe::cuts::repair_list;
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
    // The digests of the pinned I_a menu's set and order.
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
    let binding = Binding {
        request: menu_request(&set, &order, item as u64),
        cap: twist.grip as u32,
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

/// The kernel's whole list at `cap` after the first `n` twists of the journal.
fn kernel_list(n: usize, cap: i64) -> Value {
    let mut state = State::new(Some(Arc::new(menu())));
    for twist in twists(n) {
        assert_eq!(state.apply(&exact(), &twist, None, &[]).unwrap().status, Status::Admissible);
    }
    repair_list(&exact(), &state, cap, None, None, None).expect("no engine error")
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
        let Value::Object(mut args) = letter(twist) else { panic!("a letter is an object") };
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
        let watch = move |step: ReadStep| {
            LEAVES.with_borrow_mut(|leaves| _ = leaves.get_or_insert_with(|| Leaves(leave.clone())));
            seen.lock().unwrap().push((step, std::thread::current().name().unwrap_or_default().to_owned()));
            if holds(step) && arms.swap(false, Ordering::SeqCst) {
                let _ = arrive.send(());
                // A test that failed let its end of the channel go.
                let _ = wait.lock().map(|wait| wait.recv());
                then();
            }
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.host }.watch_reads(Arc::new(watch));
        Hand { armed, reached, go, left, steps }
    }

    fn arm(&self) {
        self.armed.store(true, Ordering::SeqCst);
    }

    /// Waits until the worker is held.
    fn held(&self) {
        self.reached.recv().expect("the worker comes to the step");
    }

    /// Asks for the list at `cap` and returns once the worker is held in it; the ask's receipt.
    fn hold(&self, run: &Run, cap: i64) -> Value {
        self.arm();
        let sent = run.ask(cap);
        self.held();
        sent
    }

    fn go(&self) {
        self.go.send(()).expect("the worker waits");
    }

    /// How many threads of the worker's have ended since the last call.
    fn left(&self) -> usize {
        self.left.try_iter().count()
    }

    fn count(&self, of: fn(ReadStep) -> bool) -> usize {
        self.steps.lock().unwrap().iter().filter(|(step, _)| of(*step)).count()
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

fn at_end(step: ReadStep) -> bool {
    matches!(step, ReadStep::Done(_))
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
                PostedTurnKey => {
                    let (chord, mut ticket, mut answer) = ("KeyJ", 0, M6hKeyAnswer::default());
                    // SAFETY: a live handle, readable chord bytes and writable outputs.
                    unsafe {
                        run.ok(m6h_key_post(run.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket));
                        while answer.ticket != ticket {
                            std::thread::yield_now();
                            run.ok(m6h_key_poll(run.host, &mut answer));
                        }
                        run.ok(m6h_key_up(run.host, chord.as_ptr(), chord.len()));
                    }
                    assert_eq!((answer.code, answer.press), (M6H_OK, M6H_PRESS_COMMITTED), "{what}");
                }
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
