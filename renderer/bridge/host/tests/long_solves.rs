//! What a long solve costs the frame's thread (K2, wiring round 2: W16 and W17). Nothing that the window waits for may grow
//! with the length of a solve.
//!
//! What must never happen:
//! - A solve is taken over whose journal another program changed while it was opened, before the worker's last look at it
//!   or after that. The present solve stays open, and the changed journal stays as it is.
//! - The lock of a solve is let go between the worker's reading and the taking over.
//! - A record of a solve shows steps that were made after it was asked for, or a commit waits for one that is being read
//!   (`record_views/films.rs`: `a_record_is_of_the_moment_that_it_was_asked_for`).
//!
//! No test here looks at the clock. Each counts what the calling thread does in one call of the host: the bytes that it
//! reads from files (as Linux counts them) and the bytes that it asks memory for. A call that reads or copies the solve
//! gives itself away by both. `measured` writes the times beside them, for solves of 100, 10,000 and 100,000 actions:
//!
//! ```text
//! cargo test --release --config profile.release.debug-assertions=true -p c600-shell-host --test long_solves \
//!     -- --ignored --nocapture measured
//! ```
//!
//! The solves are written, not played: a short one is made through the host's own code, and its last two actions, a turn
//! and the turn back, are repeated with their numbers going on, each with its note and an object. An opening checks every
//! one of them as it does any.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs::{self, FileTimes};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use c600_command::{FrameChain, FrameStamp, PresentedFrame, ShownPreview, Status, Transaction};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_session::command_store::SessionDisk;
use c600_session::disk::FsDisk;
use c600_session::journal;
use c600_shell_host::films::{m6h_film_close, m6h_film_open, m6h_film_state};
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_lifecycle_start, m6h_lifecycle_take, OpeningStep};
use c600_shell_host::results::m6h_jobs;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::{overlay, preload::load_exact, *};
use common::{functions, support::SIZE, Shim};

/// Longer than anything here takes on a busy machine. Only a test that failed waits for so long.
const NEVER: Duration = Duration::from_secs(600);
/// The lengths that the tests compare. The long solve's journal has some megabytes, and the list of its actions ten times as
/// many.
const SHORT: usize = 100;
const LONG: usize = 5_000;

// ---------- What this thread does ----------

thread_local! {
    static ASKED: Cell<u64> = const { Cell::new(0) };
}

/// The system's memory, with what each thread asked it for.
struct Counting;

// SAFETY: every call goes on to the system's allocator as it came; the count is a plain number of the calling thread.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ASKED.try_with(|asked| asked.set(asked.get() + layout.size() as u64));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = ASKED.try_with(|asked| asked.set(asked.get() + layout.size() as u64));
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let _ = ASKED.try_with(|asked| asked.set(asked.get() + size as u64));
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

/// The bytes that this thread read so far, from whatever file; 0 where the system does not say.
fn read_so_far() -> u64 {
    let told = fs::read_to_string("/proc/thread-self/io").unwrap_or_default();
    told.lines().find_map(|line| line.strip_prefix("rchar: ")?.parse().ok()).unwrap_or(0)
}

/// What one call did on the thread that made it.
#[derive(Clone, Copy, Debug)]
struct Cost {
    read: u64,
    asked: u64,
    took: Duration,
}

fn cost<T>(call: impl FnOnce() -> T) -> (T, Cost) {
    let (read, asked) = (read_so_far(), ASKED.get());
    let start = Instant::now();
    let made = call();
    let (took, asked) = (start.elapsed(), ASKED.get() - asked);
    // The look at the count itself reads a few lines.
    (made, Cost { read: read_so_far().saturating_sub(read), asked, took })
}

/// That the long solve cost the thread no more than the short one, but for `each` bytes of memory for an action.
fn alike(what: &str, short: Cost, long: Cost, each: u64) {
    println!("{what}: {short:?} for {SHORT} actions, {long:?} for {LONG}");
    assert!(long.read <= short.read + 10_000, "{what} reads the solve: {short:?}, {long:?}");
    let more = (LONG - SHORT) as u64 * each;
    assert!(long.asked <= short.asked + more, "{what} copies the solve: {short:?}, {long:?}");
}

// ---------- The solves ----------

fn repo() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}
fn menu() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn path(p: &Path) -> Value {
    text(p.to_str().unwrap())
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Temp {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("long-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Temp(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Makes the solve of `actions` actions in `folder`.
fn solve(folder: &Path, actions: usize) {
    let kernel = Arc::new(Kernel::load(&repo().join("assets")).unwrap());
    let exact = load_exact(&repo().join("assets")).unwrap();
    let (gate, menu) = (overlay::checkout_gate().unwrap(), menu());
    let opening = Opening {
        kernel,
        exact: Box::new(move || Ok(exact)),
        folder,
        menu_file: &menu,
        overlay: None,
        gate: &gate,
        disk: None,
    };
    let disk = Box::new(FsDisk::new(folder).unwrap());
    let mut turns = Turns::create_on(opening, Puzzle::JumbleOff, disk, "a long solve", None).unwrap();
    for (n, turn) in [7, 11, -11, 11, -11].into_iter().enumerate() {
        let letters = Value::Array(vec![Value::Int(turn)]);
        let word = Value::Array(vec![json::object([("kind", text("word")), ("moves", letters)])]);
        let draft = json::object([("draft", json::object([("recipe", word)]))]);
        let receipt = turns.invoke("operation.preview", draft).unwrap();
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        turns.run_jobs().unwrap();
        let pending = turns.pending().unwrap();
        let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
        let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: n as u64 + 1 };
        turns.present(&PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn }).unwrap();
        let receipt = turns.invoke("operation.execute", json::object([("preview", Value::Int(pending.id as i64))]));
        let receipt = receipt.unwrap();
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }
    drop(turns);
    let read = SessionDisk::existing(folder).unwrap().read_once(false).unwrap();
    let made: Vec<Transaction> = read.transactions().iter().cloned().collect();
    drop(read);
    let (all, step) = (made.len(), made[4].revision.state - made[3].revision.state);
    assert_eq!((all, made[2].post.as_str()), (5, made[4].post.as_str()));
    let noted = fs::read_to_string(folder.join("notes")).unwrap();
    let noted: Vec<Value> = noted.lines().map(|line| json::parse(line.as_bytes()).unwrap()).collect();
    assert_eq!(noted.len(), all, "each action has its note");
    let (mut frames, mut notes) = (Vec::new(), String::new());
    for n in all..actions {
        let mut next = made[3 + (n - 3) % 2].clone();
        let order = n as u64 + 1;
        (next.order, next.event) = (order, format!("e{order}"));
        next.command = format!("shell/{}", 1_000_000 + n);
        next.revision.head.clone_from(&next.event);
        next.revision.state = made[4].revision.state + step * (order - 5);
        let record = json::object([("record", text("command_action")), ("transaction", next.to_json())]);
        let frame = record.canonical().into_bytes();
        let Value::Object(mut note) = noted[3 + (n - 3) % 2].clone() else { panic!("a note is an object") };
        note.insert("digest".into(), text(&sha256_hex(&frame)));
        note.insert("order".into(), Value::Int(order as i64));
        notes.push_str(&Value::Object(note).canonical());
        notes.push('\n');
        frames.extend(journal::frame(&frame));
        // An object for each action, as many as the records of a long solve. Nothing names these.
        let object = format!("\"{n}\"");
        fs::write(folder.join("objects").join(sha256_hex(object.as_bytes())), object).unwrap();
    }
    for (file, more) in [("journal", frames), ("notes", notes.into_bytes())] {
        fs::File::options().append(true).open(folder.join(file)).unwrap().write_all(&more).unwrap();
    }
}

// ---------- The host ----------

/// The host, its device, and how long an opening may take.
struct Run(*mut ShellHost, *mut Shim, Duration);
impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: both were made by `Run::new` and nothing uses them any more.
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    call(ptr::null_mut(), 0, &mut size);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

// SAFETY, for every call below: the handle is live, this thread alone uses it, and the bytes are readable.
impl Run {
    fn new() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let (assets, mut host) = (repo().join("assets"), ptr::null_mut());
        let assets = assets.to_str().unwrap();
        unsafe {
            assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run(host, shim, NEVER);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run
        }
    }
    fn error(&self) -> String {
        read(|b, n, s| unsafe { m6h_last_error(self.0, b, n, s) })
    }
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }
    fn answer(&self) -> Value {
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.0, b, n, s) }).as_bytes()).unwrap()
    }
    /// The request of the row that opens the solve in `folder` again.
    fn resume(folder: &Path) -> String {
        let args = json::object([("session", path(folder)), ("menu", path(&menu()))]);
        json::object([("row", text("session.resume")), ("args", args)]).canonical()
    }
    /// Has the worker open the solve in `folder` and returns once it waits to be taken over; the opening's number.
    fn stands(&self, folder: &Path) -> u64 {
        let (job, stands) = self.ends(folder);
        assert!(stands, "the solve does not open");
        job
    }
    /// The same, or that the worker refused it.
    fn ends(&self, folder: &Path) -> (u64, bool) {
        let (request, mut job, start) = (Run::resume(folder), 0, Instant::now());
        self.ok(unsafe { m6h_lifecycle_start(self.0, request.as_ptr(), request.len(), &mut job) });
        loop {
            match self.waits() {
                Some(true) => return (job, true),
                None => return (job, false),
                Some(false) => assert!(start.elapsed() < self.2, "the opening does not end"),
            }
            self.ok(unsafe { m6h_pump(self.0) });
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    /// Calls `watch` at every step of the worker.
    fn watch(&self, watch: impl Fn(OpeningStep) + Send + Sync + 'static) {
        unsafe { (*self.0).watch_openings(Arc::new(watch)) };
    }
    /// Whether the opening waits to be taken over, if there is one.
    fn waits(&self) -> Option<bool> {
        self.ok(unsafe { m6h_jobs(self.0) });
        let jobs = self.answer();
        let jobs = jobs.get("jobs").unwrap().as_array().unwrap();
        let mine = jobs.iter().find(|job| job.get("owner") == Some(&text("opening")))?;
        Some(mine.get("state") == Some(&text("waiting")))
    }
    fn take(&self, job: u64) -> i32 {
        unsafe { m6h_lifecycle_take(self.0, job) }
    }
    fn opened(&self, folder: &Path) {
        let job = self.stands(folder);
        self.ok(self.take(job));
    }
    /// The folder of the open solve.
    fn open(&self) -> Option<PathBuf> {
        let request = "{}";
        self.ok(unsafe { m6h_lifecycle(self.0, request.as_ptr(), request.len()) });
        self.answer().get("folder")?.as_str().map(PathBuf::from)
    }
    /// The solver asks for the record of the whole solve.
    fn ask_record(&self) {
        let args = json::object([("view", text(VIEW)), ("source", json::object([("built_in", text("record/0"))]))])
            .canonical();
        let (row, mut job) = ("view.open", 0);
        self.ok(unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let receipt = self.answer();
        let accepted = Some(&text("accepted"));
        assert_eq!(receipt.get("status").and_then(|status| status.get("name")), accepted, "{}", receipt.canonical());
    }
    fn film(&self, call: unsafe extern "C" fn(*mut ShellHost, *const u8, usize) -> i32) -> Value {
        self.ok(unsafe { call(self.0, VIEW.as_ptr(), VIEW.len()) });
        self.answer()
    }
}

const VIEW: &str = "past";

// ---------- W12: a damaged solve ----------

/// The question about a damaged solve, which an opening found, costs the frame's thread the same for a long solve as for a
/// short one, and a journal that is another one since is read again.
#[test]
fn a_look_at_a_damaged_solve_does_not_grow_with_it() {
    let (tmp, run) = (Temp::new("damaged"), Run::new());
    let look = |folder: &Path| {
        let asked = json::object([("inspect", path(folder)), ("whole", Value::Bool(true))]).canonical();
        let (code, spent) = cost(|| unsafe { m6h_lifecycle(run.0, asked.as_ptr(), asked.len()) });
        run.ok(code);
        let Value::Object(answer) = run.answer() else { panic!("an object") };
        let told: Vec<&str> = answer.keys().map(String::as_str).collect();
        assert_eq!(told, ["opening", "whole"], "it answers what was asked and no more");
        (answer["whole"].get("steps").and_then(Value::as_i64), spent)
    };
    let damage = |folder: &Path, back: usize| {
        let mut bytes = fs::read(folder.join("journal")).unwrap();
        let at = bytes.len() - back;
        bytes[at] ^= 1;
        fs::write(folder.join("journal"), bytes).unwrap();
    };
    // An opening whose journal is whole has read it too: a replay can still find a damage, of which nothing can be told.
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        solve(&folder, actions);
        let other = Run::new();
        other.stands(&folder);
        let (steps, spent) = look(&folder);
        assert_eq!(steps, None, "a whole solve is told as damaged");
        spent
    });
    alike("a look at a whole solve", short, long, 1);
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        damage(&folder, 100);
        assert!(!run.ends(&folder).1, "a damaged solve opens");
        let (steps, spent) = look(&folder);
        assert_eq!(steps, Some(actions as i64 - 1));
        spent
    });
    // The numbers in the sentence have more digits.
    alike("a look at a damaged solve", short, long, 1);
    // The rescue that is refused since another step is damaged by now has read the journal too.
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        damage(&folder, 900);
        let args = [
            ("from", path(&folder)),
            ("session", path(&tmp.0.join("made"))),
            ("menu", path(&menu())),
            ("steps", Value::Int(actions as i64 - 1)),
            ("confirm", Value::Bool(true)),
        ];
        let request = json::object([("row", text("session.rescue")), ("args", json::object(args))]).canonical();
        assert_ne!(unsafe { m6h_lifecycle(run.0, request.as_ptr(), request.len()) }, M6H_OK);
        let (steps, spent) = look(&folder);
        assert!(run.error().contains(&format!("whole up to step {}.", steps.unwrap())), "{}", run.error());
        assert!(steps.unwrap() < actions as i64 - 1);
        spent
    });
    alike("a look after a rescue that was refused", short, long, 1);
    // In the solve that was looked at last an earlier step is damaged now, and the look says so. A full inspection says the same.
    let folder = tmp.0.join(LONG.to_string());
    damage(&folder, 3_000);
    let steps = look(&folder).0.unwrap();
    assert!(steps < LONG as i64 - 1, "the look is of an earlier journal: {steps}");
    let asked = json::object([("inspect", path(&folder))]).canonical();
    run.ok(unsafe { m6h_lifecycle(run.0, asked.as_ptr(), asked.len()) });
    assert_eq!(run.answer().get("whole").unwrap().get("steps"), Some(&Value::Int(steps)));
    // A look at a journal that changed since reads it, and the next one, before the next question, reads it no more.
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        damage(&folder, 5_000);
        let first = look(&folder).0;
        let (again, spent) = look(&folder);
        assert_eq!(again, first);
        spent
    });
    alike("a second look at a journal that changed", short, long, 1);
}

// ---------- W16: a solve that is taken over ----------

/// Never: the taking over of a solve that the worker opened costs the frame more, the longer the solve is.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "only Linux tells what a thread reads")]
fn taking_over_reads_and_copies_no_more_of_a_long_solve() {
    let tmp = Temp::new("take");
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        solve(&folder, actions);
        let run = Run::new();
        let job = run.stands(&folder);
        let (code, cost) = cost(|| run.take(job));
        run.ok(code);
        assert_eq!(run.open(), Some(folder));
        cost
    });
    alike("taking over", short, long, 20);
}

/// Changes one byte in the last frame of a journal and gives the file its time back, as no program that means well does.
fn edit(journal: &Path) -> io::Result<()> {
    let (mut bytes, time) = (fs::read(journal)?, fs::metadata(journal)?.modified()?);
    let last = bytes.len() - 20;
    bytes[last] ^= 1;
    fs::write(journal, bytes)?;
    fs::File::options().write(true).open(journal)?.set_times(FileTimes::new().set_modified(time))
}

fn taken(folder: &Path) -> bool {
    SessionDisk::existing(folder).err().is_some_and(|error| error.code == "KN4:busy.session_locked")
}

/// Never: a solve is taken over whose journal another program changed after the worker's last look, or the present solve goes, or
/// the changed file does not stay as it is. The same change while the worker still replays is refused by the worker.
#[test]
fn a_solve_that_changed_while_it_was_opened_is_not_taken_over() {
    let tmp = Temp::new("changed");
    let [open, other] = ["open", "other"].map(|name| tmp.0.join(name));
    [&open, &other].into_iter().for_each(|folder| solve(folder, 5));
    let (run, whole, journal) = (Run::new(), fs::read(other.join("journal")).unwrap(), other.join("journal"));
    run.opened(&open);
    for late in [true, false] {
        fs::write(&journal, &whole).unwrap();
        let (changed, at) = (Arc::new(Mutex::new(None)), journal.clone());
        let told = changed.clone();
        // Where the system lets nobody at the file any more, as Windows does, it does not change.
        let change = move || *told.lock().unwrap() = edit(&at).ok().and_then(|()| fs::read(&at).ok());
        let job = if late {
            run.watch(|_| ());
            let job = run.stands(&other);
            change();
            job
        } else {
            run.watch(move |step| {
                if step == OpeningStep::Replayed(5) {
                    change();
                }
            });
            let (job, stands) = run.ends(&other);
            assert!(!stands, "the worker hands over a solve that changed");
            job
        };
        let changed = changed.lock().unwrap().take();
        if let Some(changed) = changed {
            assert_ne!(run.take(job), M6H_OK, "{late}");
            assert!(run.error().contains("changed while it was being opened"), "{late}: {}", run.error());
            assert_eq!(run.open().as_ref(), Some(&open), "{late}");
            assert!(fs::read(&journal).unwrap() == changed, "{late}");
            assert!(!taken(&other), "a solve that was refused is let go");
        } else {
            assert!(late);
            run.ok(run.take(job));
            run.opened(&open);
        }
    }
    // As it was it opens, and its second epoch stands behind it.
    fs::write(&journal, &whole).unwrap();
    run.watch(|_| ());
    run.opened(&other);
    assert!(fs::read(&journal).unwrap().starts_with(&whole));
}

/// Never: another program gets the solve between the worker's first look and the end of the session that took it over.
#[test]
fn nobody_else_gets_a_solve_while_it_is_opened_and_taken_over() {
    let tmp = Temp::new("lock");
    let folder = tmp.0.join("solve");
    solve(&folder, 5);
    let (run, free, at) = (Run::new(), Arc::new(Mutex::new(Vec::new())), folder.clone());
    let seen = free.clone();
    run.watch(move |step| {
        if !taken(&at) {
            seen.lock().unwrap().push(step);
        }
    });
    let job = run.stands(&folder);
    assert!(taken(&folder));
    run.ok(run.take(job));
    assert!(taken(&folder));
    assert_eq!(*free.lock().unwrap(), [OpeningStep::Reading], "before the first look nobody has it yet");
    drop(run);
    assert!(!taken(&folder));
}

// ---------- W17: a record of a solve ----------

/// Never: asking for a solve's record costs the frame more, the longer the solve is.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "only Linux tells what a thread reads")]
fn asking_for_a_record_reads_and_copies_no_more_of_a_long_solve() {
    let tmp = Temp::new("record");
    let [short, long] = [SHORT, LONG].map(|actions| {
        let folder = tmp.0.join(actions.to_string());
        solve(&folder, actions);
        let run = Run::new();
        run.opened(&folder);
        let ((), cost) = cost(|| {
            run.ask_record();
            run.film(m6h_film_open);
        });
        run.film(m6h_film_close);
        cost
    });
    // `solve.record`, which the row asks first, still walks the solve's steps and their notes, and counts on every line of the
    // solve what was tried there (`SolveTree::counts`): about 370 bytes an action. A copy of an action has about ten thousand.
    alike("asking for a record", short, long, 500);
}

/// Never: a record that is still being read keeps the solver in its solve, or goes on in the next one. Its thread stands still
/// here until it is told to stop.
#[test]
fn a_solve_is_left_while_its_record_is_read() {
    let tmp = Temp::new("leave");
    let [one, other] = ["one", "other"].map(|name| tmp.0.join(name));
    [(&one, 20), (&other, 5)].into_iter().for_each(|(folder, actions)| solve(folder, actions));
    let run = Run::new();
    run.opened(&one);
    run.ask_record();
    let (began, begins) = channel();
    let stands = move |stop: &AtomicBool| {
        began.send(()).unwrap();
        while !stop.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
    };
    // SAFETY: a live handle between two calls.
    unsafe { (*run.0).watch_film(Some(Arc::new(stands))) };
    run.film(m6h_film_open);
    begins.recv_timeout(NEVER).unwrap();
    run.opened(&other);
    assert!(!taken(&one), "a record holds the solve that was left");
    assert_ne!(unsafe { m6h_film_state(run.0, VIEW.as_ptr(), VIEW.len()) }, M6H_OK, "the record went along");
    for (back, positions) in [(None, 6), (Some(&one), 21)] {
        back.into_iter().for_each(|folder| run.opened(folder));
        run.ask_record();
        run.film(m6h_film_open);
        let start = Instant::now();
        let done = loop {
            let state = run.film(m6h_film_state);
            if state.get("status") != Some(&text("pending")) {
                break state;
            }
            assert!(start.elapsed() < NEVER, "the record does not end");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!((done.get("why"), done.get("calculated")), (Some(&Value::Null), Some(&Value::Int(positions))));
    }
}

// ---------- The times ----------

/// The times on this machine of both, for a solve of 100, of 10,000 and of 100,000 actions, each after a first one that
/// fills what a program loads once. `C600_LONG_SOLVES` names a folder that keeps the solves for the next run.
#[test]
#[ignore = "measures"]
fn measured() {
    let kept = std::env::var_os("C600_LONG_SOLVES").map(PathBuf::from);
    let tmp = Temp::new("measured");
    let mut run = Run::new();
    // The worker may need more than ten minutes for the longest one.
    run.2 = Duration::from_secs(6 * 3600);
    for actions in [100, 100, 10_000, 100_000] {
        let made = kept.as_ref().unwrap_or(&tmp.0).join(actions.to_string());
        if !made.is_dir() {
            solve(&made, actions);
        }
        let [first, again] = ["first", "again"].map(|name| tmp.0.join(format!("{actions}-{name}")));
        for to in [&first, &again] {
            let _ = fs::remove_dir_all(to);
            copy(&made, to);
        }
        let start = Instant::now();
        let job = run.stands(&first);
        let worker = start.elapsed();
        let (code, over_short) = cost(|| run.take(job));
        run.ok(code);
        // The solve that is left is as long as the one that comes.
        let job = run.stands(&again);
        let (code, over_long) = cost(|| run.take(job));
        run.ok(code);
        let ((), record) = cost(|| run.ask_record());
        let (_, start) = cost(|| run.film(m6h_film_open));
        let (_, closed) = cost(|| run.film(m6h_film_close));
        println!("{actions} actions, journal {} bytes", fs::metadata(made.join("journal")).unwrap().len());
        println!("  the worker opens it         {worker:?}");
        println!("  taken over                  {over_short:?}");
        println!("  taken over from an equal    {over_long:?}");
        println!("  its record asked for        {record:?}");
        println!("  its worker started          {start:?}");
        println!("  the record closed           {closed:?}");
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}
