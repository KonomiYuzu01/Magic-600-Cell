//! K2 P7-03: the live observation of the open jumbled solve through the host's C interface: what it is of, when it is
//! published and when not, and its numbers against the kernel's own reads.

#[path = "../clock/mod.rs"]
mod clock;

use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Mutex, OnceLock};

use c600_display::jumble::contacts::contact_graph;
use c600_display::produce::GeometryInput;
use c600_jumble::model::{NP, POLES};
use c600_jumble::observe::{self, Batch, Rows, Scope};
use c600_jumble::state::State;
use c600_jumble::Context as Exact;
use c600_kernel::Kernel;
use c600_shell_host::observation::{m6h_observation, m6h_observation_poses, Probe};
use c600_shell_host::turns::Head;

use super::*;

const JUMBLE_KEYS: [&str; 3] = ["KeyJ", "Shift+KeyK", "KeyL"];

fn model() -> &'static (Arc<Kernel>, Arc<Exact>) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Exact>)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let assets = checkout().join("assets");
        (Arc::new(Kernel::load(&assets).expect("the model")), load_exact(&assets).expect("the exact model"))
    })
}

/// What `make` makes of `folder` with the exact model `exact`, under the kernel check of `run`'s own handle.
fn opened(run: &Run, exact: &Arc<Exact>, folder: &Path, make: impl FnOnce(Opening) -> Result<Turns, String>) -> Turns {
    let kernel = &model().0;
    let gate = host(run).gate().expect("the kernel check");
    let menu = menu();
    make(Opening {
        kernel: kernel.clone(),
        exact: Box::new(|| Ok(exact.clone())),
        folder,
        menu_file: Path::new(&menu),
        overlay: None,
        gate: &gate,
        disk: None,
    })
    .expect("a session")
}

/// A new jumble-on session in `folder`.
fn created(run: &Run, folder: &str) -> Turns {
    opened(run, &model().1, Path::new(folder), |opening| Turns::create(opening, Puzzle::JumbleOn))
}

/// A new jumble-on session in `folder`, after the first `turns` turns of the visible start EJ4.
fn jumbled(run: &Run, folder: &str, turns: usize) -> Turns {
    let words = std::fs::read(checkout().join("renderer/shell/k2_reference/ej_words.json")).expect("the words");
    let states = field(&json::parse(&words).expect("JSON"), "states");
    let start = states.as_array().expect("a list").iter().find(|start| field(start, "name") == string("EJ4"));
    let word = field(start.expect("EJ4"), "word");
    let mut session = created(run, folder);
    for letter in &word.as_array().expect("letters")[..turns] {
        let [cap, item] = [0, 1].map(|at| letter.as_array().expect("two")[at].as_i64().expect("a number"));
        session.twist_letter(cap as u32, item as u64).expect("the turn commits");
    }
    session
}

/// The session that `folder` holds, opened again.
fn resumed(run: &Run, folder: &Path) -> Turns {
    opened(run, &model().1, folder, Turns::resume)
}

fn poses(turns: &mut Turns) -> State {
    let Head::Jumbled(_, state) = turns.head().expect("a head") else { panic!("Jumble is on") };
    state
}

/// The start state `task` that `c600-k2-fixtures` makes, as a session folder under the build's temporary folder.
fn made(task: &str) -> PathBuf {
    let out = PathBuf::from(fresh(&format!("made-{task}")));
    let mut command = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"));
    command.arg("--assets").arg(checkout().join("assets")).args(["--menu", &menu(), "--task", task]);
    command.arg("--out").arg(&out).arg("--words").arg(checkout().join("renderer/shell/k2_reference/ej_words.json"));
    let done = command.output().expect("the program runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    out.join(task).join("session")
}

/// What the worker's thread was given to read, and the hold that stops it at one look.
#[derive(Default)]
struct Worker {
    /// The digest of each state, with the number of the read's last look at its flag.
    reads: Mutex<Vec<(String, u64)>>,
    held: AtomicBool,
    /// The look at which a read is held: 0 is before it begins.
    at: AtomicU64,
}

impl Worker {
    fn reads(&self) -> Vec<(String, u64)> {
        self.reads.lock().expect("the list").clone()
    }

    fn started(&self) -> Vec<String> {
        self.reads().into_iter().map(|(digest, _)| digest).collect()
    }

    fn hold(&self, held: bool) {
        self.held.store(held, Ordering::SeqCst);
    }

    /// Asks and pumps, as the window does, until the worker began its read number `count`.
    #[track_caller]
    fn begins(&self, run: &Run, count: usize) {
        let began = || {
            run.settle();
            ask(run, M6H_NONE, 0);
            self.reads().len() >= count
        };
        wait(began, "the read begins");
        assert_eq!(self.reads().len(), count);
    }

    /// [`Worker::begins`], and holds that read at its look number `look`.
    #[track_caller]
    fn holds_at(&self, run: &Run, count: usize, look: u64) {
        self.at.store(look, Ordering::SeqCst);
        self.hold(true);
        self.begins(run, count);
        wait(|| self.reads()[count - 1].1 == look, "the read is at its look");
    }
}

#[track_caller]
fn wait(mut done: impl FnMut() -> bool, what: &str) {
    let end = Instant::now() + Duration::from_secs(120);
    while !done() {
        assert!(Instant::now() < end, "timed out: {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Has `run`'s worker report to the answer at each look and wait before a read while it is held. The second value is the
/// probe itself, of which each running thread holds one more.
fn watch(run: &Run, held: bool) -> (Arc<Worker>, Probe) {
    let worker = Arc::new(Worker { held: AtomicBool::new(held), ..Worker::default() });
    let on = worker.clone();
    let probe: Probe = Arc::new(move |digest, look, _| {
        let mut reads = on.reads.lock().expect("the list");
        match look {
            0 => reads.push((digest.to_owned(), 0)),
            look => reads.last_mut().expect("a read").1 = look,
        }
        drop(reads);
        // Not for ever: the handle's end waits for this thread, that of a failing test too.
        let end = Instant::now() + Duration::from_secs(20);
        while look == on.at.load(Ordering::SeqCst) && on.held.load(Ordering::SeqCst) && Instant::now() < end {
            thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    });
    hook(run, probe.clone());
    (worker, probe)
}

fn hook(run: &Run, probe: Probe) {
    host(run).observation.probe = Some(probe);
}

#[allow(clippy::mut_from_ref)]
fn host(run: &Run) -> &mut ShellHost {
    // SAFETY: a live handle, used on this thread only and between calls.
    unsafe { &mut *run.host }
}

/// Makes `turns`, the session of `folder`, the open one.
fn begin(run: &Run, turns: Turns, folder: &Path) {
    host(run).start_session(turns, folder).expect("the session starts");
    run.settle();
}

/// A host that observes a new jumble-on session, its worker watched ([`watch`]) from the first read on.
fn begun(name: &str, held: bool) -> (Run, Arc<Worker>) {
    let run = Run::empty(name);
    let (worker, _) = watch(&run, held);
    begin(&run, created(&run, &run.folder), Path::new(&run.folder));
    (run, worker)
}

fn ask(run: &Run, cap: u32, known: u64) -> u64 {
    let mut counter = 0;
    // SAFETY: a live handle and a writable number.
    run.ok(unsafe { m6h_observation(run.host, cap, known, &mut counter) });
    counter
}

/// The present answer. Whenever it holds numbers, they are those of the state its key names, which the display shows.
fn observation(run: &Run, cap: u32) -> Value {
    let counter = ask(run, cap, 0);
    let answer = run.answer();
    assert_eq!((field(&answer, "version"), field(&answer, "counter")), (int(1), int(counter as i64)));
    let state = state(&answer);
    let seen = field(&answer, "observation");
    let early = field(&answer, "early");
    if early != Value::Null {
        assert_eq!(state, "pending");
        assert_eq!(field(&early, "state_digest"), field(&answer, "key/digest"));
        assert_eq!(field(&answer, "revision"), int(*run.adopted().last().unwrap() as i64));
        assert!(early.get("caps").is_none() && early.get("complete").is_none());
    }
    assert_eq!(seen != Value::Null, ["complete", "incomplete"].contains(&state.as_str()), "{state}");
    assert_eq!(field(&answer, "message") != Value::Null, state == "failed", "{state}");
    assert_eq!(field(&answer, "key") == Value::Null, state == "off", "{state}");
    if seen != Value::Null {
        assert_eq!(field(&seen, "state_digest"), field(&answer, "key/digest"), "numbers of another state");
        assert_eq!(field(&seen, "identity/menu_id"), field(&answer, "key/menu"));
        assert_eq!(field(&seen, "named_cap"), field(&answer, "key/cap"));
        assert_eq!(field(&answer, "revision"), int(*run.adopted().last().expect("a head") as i64), "the shown head's");
    }
    answer
}

fn state(answer: &Value) -> String {
    field(answer, "state").as_str().expect("a state").to_owned()
}

/// Pumps as the window does until the observation is no longer pending.
fn settled(run: &Run, cap: u32) -> Value {
    let mut answer = observation(run, cap);
    wait(
        || {
            run.settle();
            answer = observation(run, cap);
            state(&answer) != "pending"
        },
        "the observation ends",
    );
    answer
}

fn undo(run: &Run) {
    run.invoke("session.undo", step_back(&run.receipt(), "undo"));
    run.settle();
}

/// Posts a key that does nothing: its batch has the session until the keys are polled ([`landed`]).
fn post(run: &Run) {
    let (chord, mut ticket) = ("F13", 0);
    // SAFETY: a live handle, readable bytes and a writable ticket.
    run.ok(unsafe { m6h_key_post(run.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
}

/// Polls until the posted key is answered.
fn landed(run: &Run) {
    let mut answer = M6hKeyAnswer::default();
    let answered = || {
        // SAFETY: a live handle and a writable answer.
        run.ok(unsafe { m6h_key_poll(run.host, &mut answer) });
        answer.ticket != 0
    };
    wait(answered, "the key is answered");
}

/// The engine revision that shows the present head.
fn shown_at(run: &Run) -> Value {
    field(&run.receipt(), "display/engine_revision")
}

fn head(run: &Run) -> String {
    field(&run.receipt(), "after/digest").as_str().expect("a digest").to_owned()
}

// The probe holds the worker just after it offers the first part. No sleeps to guess which part a frame will see.
fn between_parts(name: &str) -> (Run, Arc<Worker>, Probe, Value) {
    let run = Run::empty(name);
    let (worker, probe) = watch(&run, true);
    begin(&run, jumbled(&run, &run.folder, 3), Path::new(&run.folder));
    let first = observation(&run, 56);
    assert_eq!(field(&first, "early"), Value::Null);
    wait(|| worker.started().len() == 1, "the question starts a read");
    worker.at.store(u64::MAX, Ordering::SeqCst);
    wait(|| worker.reads()[0].1 == u64::MAX, "early publication");
    let part = observation(&run, 56);
    assert_ne!(field(&first, "counter"), field(&part, "counter"));
    assert_ne!(field(&part, "early"), Value::Null);
    (run, worker, probe, part)
}

#[test]
fn early_is_only_of_the_adopted_head() {
    let (run, worker, _, part) = between_parts("early-head");
    assert_eq!(run.press("KeyL").0, M6H_PRESS_COMMITTED);
    run.settle();
    let next = observation(&run, 56);
    worker.hold(false);
    assert_ne!(field(&part, "key/digest"), field(&next, "key/digest"));
    assert_eq!(field(&next, "early"), Value::Null);
    assert_eq!(field(&next, "observation"), Value::Null);
    assert_eq!(field(&settled(&run, 56), "observation/state_digest"), field(&next, "key/digest"));
}

#[test]
fn early_never_reports_a_cap_or_a_finished_read() {
    let (run, worker, _, part) = between_parts("early-pending");
    assert_eq!(state(&part), "pending");
    assert_eq!(field(&part, "observation"), Value::Null);
    assert_eq!(observation(&run, 56), part);
    worker.hold(false);
    let whole = settled(&run, 56);
    assert_eq!(state(&whole), "complete");
    assert_eq!(field(&whole, "early"), Value::Null);
    assert_ne!(field(&whole, "counter"), field(&part, "counter"));
    for k in ["off_lattice", "heights", "state_digest"] {
        assert_eq!(field(&part, &format!("early/{k}")), field(&whole, &format!("observation/{k}")));
    }
    assert_eq!(
        field(&part, "early/domains"),
        int(field(&whole, "observation/domains").as_array().unwrap().len() as i64)
    );
}

#[test]
fn early_cancelled_read_stays_gone_even_on_undo_and_joins_on_drop() {
    let (run, worker, probe, part) = between_parts("early-undo");
    assert_eq!(run.press("KeyL").0, M6H_PRESS_COMMITTED);
    run.settle();
    undo(&run);
    let back = observation(&run, 56);
    worker.hold(false);
    assert_eq!(field(&part, "key/digest"), field(&back, "key/digest"));
    assert_eq!(field(&back, "early"), Value::Null);
    assert_eq!(field(&back, "observation"), Value::Null);
    drop(run);
    assert_eq!(Arc::strong_count(&probe), 1);
    assert_eq!(worker.reads()[0].1, u64::MAX, "cancel ended the read at the first part");
}

#[test]
fn early_needs_a_question_and_frames_do_not_wait() {
    let run = Run::empty("early-asked");
    let (gate, pass) = clock::Gate::new();
    let started = Arc::new(AtomicU64::new(0));
    let started_w = started.clone();
    let probe: Probe = Arc::new(move |_, look, _| {
        if look == 0 {
            started_w.fetch_add(1, Ordering::SeqCst);
            pass.block();
        }
        Ok(())
    });
    hook(&run, probe);
    begin(&run, created(&run, &run.folder), Path::new(&run.folder));
    for _ in 0..5 {
        run.settle();
    }
    assert_eq!(started.load(Ordering::SeqCst), 0);
    let first = observation(&run, M6H_NONE);
    gate.wait_arrived("the observation read began");
    gate.did_not_wait("a frame waited for the held observation read", || {
        for _ in 0..5 {
            run.settle();
            assert_eq!(observation(&run, M6H_NONE), first);
        }
    });
}

/// The first head's read is held while ten more heads follow: no answer shows it under another key, and it leaves one
/// read, the newest head's.
#[test]
fn heads_in_a_row_leave_one_observation_and_never_the_numbers_of_an_earlier_one() {
    let (run, worker) = begun("observed-heads", true);
    let first = head(&run);
    let answer = observation(&run, M6H_NONE);
    assert_eq!((state(&answer), field(&answer, "key/digest")), ("pending".to_owned(), string(&first)));
    worker.begins(&run, 1);
    for turn in 0..10 {
        assert_eq!(run.press(JUMBLE_KEYS[turn % 3]).0, M6H_PRESS_COMMITTED);
        run.settle();
        let answer = observation(&run, M6H_NONE);
        assert_eq!((state(&answer), field(&answer, "key/digest")), ("pending".to_owned(), string(&head(&run))));
    }
    worker.begins(&run, 1);
    worker.hold(false);
    let answer = settled(&run, M6H_NONE);
    assert_eq!((state(&answer), field(&answer, "key/digest")), ("complete".to_owned(), string(&head(&run))));
    assert_eq!(worker.started(), [first, head(&run)]);
}

/// Without a question no head is read: no thread starts and no state is kept, whatever the number of heads. A question
/// starts the read of the present head alone, and while it runs no other state is kept beside its own.
#[test]
fn only_a_question_starts_a_read_and_holds_a_state() {
    let run = Run::empty("observed-unasked");
    let (worker, probe) = watch(&run, true);
    // A state is held with its exact model, so the holders of a model of this test's own count the states.
    let exact = load_exact(&checkout().join("assets")).expect("the exact model");
    let session = opened(&run, &exact, Path::new(&run.folder), |opening| Turns::create(opening, Puzzle::JumbleOn));
    // The pane of an earlier state keeps the model once the session is there, and no state with it.
    let holders = Arc::strong_count(&exact) + 1;
    let assert_held = |threads: usize| {
        assert_eq!(Arc::strong_count(&probe), 2 + threads, "this test's, the host's and the threads'");
        // The rows of the next turns are read ahead on a thread of their own, which ends.
        wait(|| Arc::strong_count(&exact) == holders + threads, "no state is held but the threads'");
    };
    begin(&run, session, Path::new(&run.folder));
    assert_held(0);
    for turn in 0..4 {
        assert_eq!(run.press(JUMBLE_KEYS[turn % 3]).0, M6H_PRESS_COMMITTED);
        run.settle();
        assert_held(0);
    }
    let asked = head(&run);
    assert_eq!(state(&observation(&run, M6H_NONE)), "pending");
    worker.begins(&run, 1);
    assert_eq!(worker.started(), [asked]);
    assert_held(1);
    for turn in 0..4 {
        assert_eq!(run.press(JUMBLE_KEYS[turn % 3]).0, M6H_PRESS_COMMITTED);
        assert_eq!(state(&observation(&run, M6H_NONE)), "pending");
        run.settle();
        assert_eq!(state(&observation(&run, M6H_NONE)), "pending");
        assert_held(1);
    }
    worker.hold(false);
}

/// The window's own way to open a solve gives its answer as a started session does.
#[test]
fn a_solve_that_the_window_opened_is_observed() {
    let run = Run::open("observed-opened", M6H_PUZZLE_JUMBLE_ON);
    let answer = settled(&run, M6H_NONE);
    assert_eq!((state(&answer), field(&answer, "key/digest")), ("complete".to_owned(), string(&head(&run))));
    assert_eq!(field(&answer, "revision"), shown_at(&run));
}

/// Every field of an answer is of one head, the open solve's present one: until the display has adopted it, it is
/// pending, also when its numbers are kept from before.
#[test]
fn an_answer_is_never_of_two_heads() {
    let (run, worker) = begun("observed-one-head", false);
    let on = settled(&run, M6H_NONE);
    run.invoke("session.undo", step_back(&run.receipt(), "undo"));
    let off = observation(&run, M6H_NONE);
    assert_eq!((state(&off), field(&off, "revision")), ("off".to_owned(), shown_at(&run)));
    run.settle();
    assert_eq!(state(&observation(&run, M6H_NONE)), "off");
    run.invoke("session.redo", step_back(&run.receipt(), "redo"));
    let again = observation(&run, M6H_NONE);
    assert_eq!((state(&again), field(&again, "key")), ("pending".to_owned(), field(&on, "key")));
    assert_eq!(field(&again, "revision"), shown_at(&run));
    run.settle();
    let back = observation(&run, M6H_NONE);
    assert_eq!((state(&back), field(&back, "key")), ("complete".to_owned(), field(&on, "key")));
    assert_eq!((field(&back, "revision"), field(&back, "observation")), (shown_at(&run), field(&on, "observation")));
    // Nothing is read of a head whose picture failed, until the recovery.
    let at = run.adopted().last().expect("a head") + 1;
    run.occupy(at);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, at));
    for _ in 0..3 {
        assert_eq!(run.pump(), M6H_E_UNAVAILABLE);
        let failed = observation(&run, M6H_NONE);
        assert_eq!((state(&failed), field(&failed, "revision")), ("pending".to_owned(), int(at as i64)));
        assert_eq!(field(&failed, "key/digest"), string(&head(&run)));
    }
    assert_eq!(worker.started().len(), 1);
    run.ok(run.recover());
    let shown = settled(&run, M6H_NONE);
    assert_eq!((state(&shown), field(&shown, "key/digest")), ("complete".to_owned(), string(&head(&run))));
}

/// A row or another opening changes the solve, and a posted key takes the session away before any pump: the answer is of
/// the solve after the change.
#[test]
fn a_key_batch_in_flight_leaves_no_older_solve_in_the_answer() {
    let (run, _) = begun("observed-flight", false);
    let on = settled(&run, M6H_NONE);
    // The answer beside the key batch, and the one after it.
    let beside = |run: &Run| {
        post(run);
        let answer = observation(run, M6H_NONE);
        landed(run);
        run.settle();
        answer
    };
    run.invoke("session.undo", step_back(&run.receipt(), "undo"));
    assert_eq!(state(&beside(&run)), "off");
    assert_eq!(state(&observation(&run, M6H_NONE)), "off");
    run.invoke("session.redo", step_back(&run.receipt(), "redo"));
    let again = beside(&run);
    assert_eq!((state(&again), field(&again, "key")), ("pending".to_owned(), field(&on, "key")));

    let free = field(&settled(&run, M6H_NONE), "protection_revision");
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![int(0)]))]));
    let locked = field(&beside(&run), "protection_revision");
    assert_ne!(locked, free);
    assert_eq!(field(&observation(&run, M6H_NONE), "protection_revision"), locked);

    host(&run).retire_session().expect("the session ends");
    let folder = fresh("observed-flight-other");
    host(&run).start_session(created(&run, &folder), Path::new(&folder)).expect("the session starts");
    let other = beside(&run);
    assert_eq!(state(&other), "pending");
    assert_ne!(field(&other, "key/session"), field(&on, "key/session"));
    host(&run).retire_session().expect("the session ends");
    let _ = std::fs::remove_dir_all(folder);
}

/// The two newest answers are kept: an undo to the state before gives that state's again, without another read.
#[test]
fn an_undo_to_the_state_before_gives_its_observation_again() {
    let (run, worker) = begun("observed-undo", false);
    let start = settled(&run, M6H_NONE);
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_COMMITTED);
    run.settle();
    let turned = settled(&run, M6H_NONE);
    assert_ne!(field(&turned, "key/digest"), field(&start, "key/digest"));
    undo(&run);
    let back = observation(&run, M6H_NONE);
    assert_eq!((state(&back), field(&back, "key")), ("complete".to_owned(), field(&start, "key")));
    assert_eq!(field(&back, "observation"), field(&start, "observation"));
    assert_eq!(worker.started().len(), 2);
}

/// The same state after a close and another opening is another key: the epoch and the opening are new, the numbers are
/// read again.
#[test]
fn the_same_state_opened_again_is_another_key() {
    let (run, worker) = begun("observed-again", false);
    let one = settled(&run, M6H_NONE);
    host(&run).retire_session().expect("the session ends");
    let off = observation(&run, M6H_NONE);
    assert_eq!((state(&off), field(&off, "protection_revision")), ("off".to_owned(), Value::Null));
    worker.hold(true);
    begin(&run, resumed(&run, Path::new(&run.folder)), Path::new(&run.folder));
    let two = observation(&run, M6H_NONE);
    assert_eq!(state(&two), "pending", "the old numbers are not shown for the new opening");
    for same in ["key/session", "key/digest", "key/menu"] {
        assert_eq!(field(&two, same), field(&one, same), "{same}");
    }
    for new in ["key/opening", "key/epoch"] {
        assert_ne!(field(&two, new), field(&one, new), "{new}");
    }
    worker.hold(false);
    let two = settled(&run, M6H_NONE);
    assert_eq!(field(&two, "observation"), field(&one, "observation"));
    assert_eq!(worker.started().len(), 2);
}

/// A new head ends the running read by itself, before any pump or question: at whichever look the read is, it does
/// nothing more.
#[test]
fn a_new_head_ends_the_running_read_at_its_look() {
    let run = Run::empty("observed-looks");
    // Every read has as many looks as the first one only when the shared tables are there: a read that waits for the
    // worker that builds them looks as long as it waits.
    c600_jumble::observe::tables(&model().1).expect("the shared tables");
    let (worker, probe) = watch(&run, false);
    begin(&run, created(&run, &run.folder), Path::new(&run.folder));
    assert_eq!(state(&settled(&run, M6H_NONE)), "complete");
    let looks = worker.reads()[0].1;
    assert!(looks > 100, "{looks}");
    assert_eq!(run.press("KeyL").0, M6H_PRESS_COMMITTED);
    for (read, look) in [0, 1, looks / 3, 2 * looks / 3, looks - 50].into_iter().enumerate() {
        worker.holds_at(&run, read + 2, look);
        assert_eq!(run.press(JUMBLE_KEYS[read % 3]).0, M6H_PRESS_COMMITTED);
        worker.hold(false);
        wait(|| Arc::strong_count(&probe) == 2, "the thread ends");
        assert_eq!(worker.reads()[read + 1].1, look, "nothing is done after the look");
    }
}

/// Jumble off, another session and a close, each while a read is held at one of its looks, twenty times: the read does
/// nothing more, nothing is published and no thread is left.
#[test]
fn a_read_that_loses_its_state_ends_and_publishes_nothing() {
    let run = Run::empty("observed-ends");
    let (worker, probe) = watch(&run, false);
    let mut folders = Vec::new();
    let mut open = |round: usize| {
        let folder = fresh(&format!("observed-ends-{round}"));
        begin(&run, created(&run, &folder), Path::new(&folder));
        folders.push(folder);
    };
    let off = |round: usize| assert_eq!(state(&observation(&run, M6H_NONE)), "off", "round {round}");
    for round in 0..20 {
        let (reads, look) = (worker.reads().len(), [0, 1, 40, 300][round % 4]);
        open(round);
        worker.holds_at(&run, reads + 1, look);
        assert_eq!(Arc::strong_count(&probe), 3, "this test's, the host's and the thread's");
        match round % 3 {
            0 => undo(&run),
            1 => {
                let old = field(&observation(&run, M6H_NONE), "key/session");
                host(&run).retire_session().expect("the session ends");
                open(100 + round);
                let answer = observation(&run, M6H_NONE);
                assert_eq!(state(&answer), "pending");
                assert_ne!(field(&answer, "key/session"), old);
                worker.begins(&run, reads + 1);
                worker.hold(false);
                assert_eq!(state(&settled(&run, M6H_NONE)), "complete");
                worker.begins(&run, reads + 2);
                host(&run).retire_session().expect("the session ends");
            }
            _ => drop(run.close(0)),
        }
        off(round);
        worker.hold(false);
        let ended = || {
            run.settle();
            off(round);
            Arc::strong_count(&probe) == 2
        };
        wait(ended, "the thread ends");
        assert_eq!(worker.reads()[reads].1, look, "round {round}: nothing is done after the look");
        if round % 3 == 0 {
            host(&run).retire_session().expect("the session ends");
        }
    }
    // The handle's own end tells the read to stop and waits for its thread, which here ends long after the rest.
    let looks = Arc::new(AtomicU64::new(0));
    let last = looks.clone();
    let probe: Probe = Arc::new(move |_, look, stopped| {
        last.store(look, Ordering::SeqCst);
        if look == 40 {
            let end = Instant::now() + Duration::from_secs(20);
            while !stopped.load(Ordering::SeqCst) && Instant::now() < end {
                thread::sleep(Duration::from_millis(1));
            }
            thread::sleep(Duration::from_secs(3));
        }
        Ok(())
    });
    hook(&run, probe.clone());
    open(200);
    ask(&run, M6H_NONE, 0);
    wait(|| looks.load(Ordering::SeqCst) == 40, "the read is at its look");
    drop(run);
    assert_eq!((Arc::strong_count(&probe), looks.load(Ordering::SeqCst)), (1, 40), "the handle left no thread");
    folders.iter().for_each(|folder| drop(std::fs::remove_dir_all(folder)));
}

/// A change of the locks changes what a turn may do and nothing that is observed.
#[test]
fn a_changed_lock_gives_the_same_observation_under_another_protection_revision() {
    let (run, worker) = begun("observed-lock", false);
    let free = settled(&run, 0);
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![int(0)]))]));
    run.settle();
    let locked = observation(&run, 0);
    assert_ne!(field(&locked, "protection_revision"), field(&free, "protection_revision"));
    assert_ne!(field(&locked, "counter"), field(&free, "counter"));
    for same in ["state", "key", "revision", "observation"] {
        assert_eq!(field(&locked, same), field(&free, same), "{same}");
    }
    assert_eq!(worker.started().len(), 1);
}

/// Another named cap ends no read and needs none; the counter tells the window when to read the answer again.
#[test]
fn another_named_cap_changes_its_reading_alone() {
    let run = Run::empty("observed-cap");
    let (worker, _) = watch(&run, true);
    begin(&run, jumbled(&run, &run.folder, 3), Path::new(&run.folder));
    observation(&run, 3);
    worker.begins(&run, 1);
    assert_eq!(field(&observation(&run, 0), "key/cap"), int(0));
    worker.hold(false);
    let zero = settled(&run, 0);
    let counter = ask(&run, 0, 0);
    run.ok(run.record(0));
    run.jobs();
    let other = run.answer();
    assert_eq!(ask(&run, 0, counter), counter);
    assert_eq!(run.answer(), other, "an unchanged observation is not written again");
    let caps = field(&zero, "observation/caps").as_array().expect("the caps").to_vec();
    let blocked = caps.iter().position(|cap| field(cap, "status") == string("blocked")).expect("a blocked cap");
    for cap in [599, blocked as u32] {
        let named = observation(&run, cap);
        assert_eq!(state(&named), "complete", "the numbers stay");
        assert_ne!(field(&named, "counter"), int(counter as i64));
        let reading = field(&named, "observation/named_cap_summary");
        for same in ["status", "blocked", "rim", "undefined"] {
            assert_eq!(field(&reading, same), field(&caps[cap as usize], same), "cap {cap}: {same}");
        }
    }
    let none = observation(&run, M6H_NONE);
    assert_eq!(field(&none, "key/cap"), Value::Null);
    assert_eq!(field(&none, "observation/named_cap_summary"), Value::Null);
    assert_eq!(field(&none, "observation/caps"), field(&zero, "observation/caps"));
    // SAFETY: a live handle; a null counter is allowed.
    assert_eq!(unsafe { m6h_observation(run.host, 600, 0, ptr::null_mut()) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(field(&observation(&run, M6H_NONE), "counter"), field(&none, "counter"));
    assert_eq!(worker.started().len(), 1, "one read serves every cap");
}

/// An error of the engine and a panic of the worker are answers with their words, once for their state; a new head tries
/// again.
#[test]
fn a_failed_read_says_why_once_and_a_new_head_tries_again() {
    let run = Run::empty("observed-failure");
    let tries = Arc::new(Mutex::new(0));
    let count = tries.clone();
    hook(
        &run,
        Arc::new(move |_, look, _| {
            if look > 0 {
                return Ok(());
            }
            let mut tries = count.lock().expect("the count");
            *tries += 1;
            let this = *tries;
            drop(tries);
            match this {
                1 => Err("the engine's words".to_owned()),
                2 => panic!("no such piece"),
                _ => Ok(()),
            }
        }),
    );
    begin(&run, created(&run, &run.folder), Path::new(&run.folder));
    for (this, words) in [(1, "the engine's words"), (2, "the observation panicked: no such piece")] {
        let failed = settled(&run, M6H_NONE);
        assert_eq!((state(&failed), field(&failed, "message")), ("failed".to_owned(), string(words)));
        for _ in 0..20 {
            run.settle();
            assert_eq!(observation(&run, M6H_NONE), failed);
        }
        assert_eq!(*tries.lock().expect("the count"), this);
        assert_eq!(run.press(JUMBLE_KEYS[this % 3]).0, M6H_PRESS_COMMITTED);
        run.settle();
    }
    assert_eq!(state(&settled(&run, M6H_NONE)), "complete");
}

/// A cap that the exact arithmetic did not decide under its budget is pending in the answer, with no counts.
#[test]
fn an_undecided_cap_stays_undecided() {
    let run = Run::empty("observed-budget");
    host(&run).observation.budget = Some(1);
    begin(&run, jumbled(&run, &run.folder, 3), Path::new(&run.folder));
    let answer = settled(&run, 0);
    assert_eq!(state(&answer), "incomplete");
    let caps = field(&answer, "observation/caps").as_array().expect("the caps").to_vec();
    let open: Vec<&Value> = caps.iter().filter(|cap| field(cap, "status") == string("uncertain")).collect();
    assert_eq!(int(open.len() as i64), field(&answer, "observation/uncertain_caps"));
    assert!(!open.is_empty());
    for cap in open {
        assert_eq!((field(cap, "blocked"), field(cap, "rim")), (Value::Null, Value::Null));
        assert_eq!(field(cap, "undefined"), string("uncertain_under_budget"));
    }
    assert_eq!(field(&answer, "observation/grip_n"), Value::Null);
}

/// The answer's numbers on `of` are the kernel's own reads of it.
fn assert_the_kernels(run: &Run, of: &State, off: usize) {
    let exact = &model().1;
    let answer = settled(run, M6H_NONE);
    let seen = |at: &str| field(&answer, &format!("observation/{at}"));
    let mut own = of.clone();
    assert_eq!(field(&answer, "key/digest"), string(&own.digest(exact)));
    assert_eq!((state(&answer), seen("off_lattice")), ("complete".to_owned(), int(off as i64)));

    let heights = observe::heights(exact, of).expect("the heights");
    for name in ["phi", "max_left_height"] {
        assert_eq!(seen(&format!("heights/{name}")), field(&heights, name), "{name}");
    }
    let mut by_heights: std::collections::BTreeMap<String, i64> = Default::default();
    for pose in seen("poses").as_array().expect("the poses") {
        let [left, right] = [0, 1].map(|side| field(pose, "heights").as_array().expect("two")[side].canonical());
        let count = field(pose, "count").as_i64().expect("a count");
        if count > 0 {
            *by_heights.entry(format!("{left},{right}")).or_default() += count;
        }
    }
    let by_heights = Value::Object(by_heights.into_iter().map(|(at, count)| (at, int(count))).collect());
    assert_eq!(by_heights, field(&heights, "histograms/pieces_by_heights"));

    let whole = Batch { chunk: 1 << 12, budget: None, cancel_after: None };
    let facts = observe::seam_facts(exact, &mut own, Scope::All, &whole, Rows::None, None).expect("the seam facts");
    for (ours, theirs) in
        [("total_n", "total_N"), ("on_grip", "on_grip_mismatches"), ("off_grip", "off_grip_mismatches")]
    {
        assert_eq!(seen(&format!("seams/totals/{ours}")), field(&facts, &format!("totals/{theirs}")), "{ours}");
    }
    assert_eq!(seen("seams/totals/aligned"), field(&facts, "totals/aligned"));

    let rims = observe::cuts::rim_summary(exact, &mut own, None, None).expect("the rims");
    let (rows, caps) = (field(&rims, "rows"), seen("caps"));
    let (rows, caps) = (rows.as_array().expect("the rows"), caps.as_array().expect("the caps"));
    assert_eq!((rows.len(), caps.len()), (POLES, POLES));
    for (row, cap) in rows.iter().zip(caps) {
        assert_eq!((field(cap, "status"), field(cap, "blocked")), (field(row, "status"), field(row, "blocked")));
        let rim = field(cap, "rim");
        let of = |name: &str| rim.get(name).cloned().unwrap_or(Value::Null);
        assert_eq!((of("n"), of("floor")), (field(row, "N_c"), field(row, "F_c")));
    }
    assert_eq!(seen("grip_n"), field(&rims, "grip_n"));
    // The named cap's reading: a cap with a count, and a blocked one, which has none.
    let total = seen("seams/totals/total_n").as_i64().expect("a total");
    let counted = rows.iter().position(|row| field(row, "N_c").as_i64().is_some_and(|n| n > 0)).expect("a grip");
    let blocked = rows.iter().position(|row| field(row, "status") == string("blocked")).expect("a blocked cap");
    for cap in [counted, blocked] {
        let reading = field(&observation(run, cap as u32), "observation/named_cap_summary");
        let on = field(&rows[cap], "N_c");
        let off = on.as_i64().map_or(Value::Null, |on| int(total - on));
        assert_eq!((field(&reading, "cap"), field(&reading, "status")), (int(cap as i64), field(&rows[cap], "status")));
        assert_eq!((field(&reading, "on_cap"), field(&reading, "off_cap")), (on, off), "cap {cap}");
    }
    let answer = observation(run, M6H_NONE);
    let seen = |at: &str| field(&answer, &format!("observation/{at}"));

    // The contact classes: the kernel's edges, by the names of their domains; two classes at each edge; and no more
    // classes than one above the greatest number of neighbours, which this test counts.
    let graph = contact_graph(exact, of).expect("the contacts");
    let name = |at: &Value| at.as_i64().expect("an index") as usize;
    let domains = seen("domains");
    let domains = domains.as_array().expect("the domains");
    let edges = seen("contacts/edges");
    let edges: Vec<[usize; 2]> = edges
        .as_array()
        .expect("the edges")
        .iter()
        .map(|edge| [0, 1].map(|end| name(&edge.as_array().expect("an edge")[end])))
        .collect();
    let sorted = |mut pairs: Vec<[String; 2]>| {
        pairs.iter_mut().for_each(|pair| pair.sort());
        pairs.sort();
        pairs
    };
    let text = |at: usize| domains[at].as_str().expect("a domain").to_owned();
    assert_eq!(
        sorted(edges.iter().map(|edge| edge.map(text)).collect()),
        sorted(graph.edges.iter().map(|e| [e.a, e.b].map(|at| graph.keys[at as usize].clone())).collect())
    );
    let classes: Vec<i64> =
        seen("contacts/classes").as_array().expect("the classes").iter().map(|c| c.as_i64().expect("one")).collect();
    let lattice = name(&seen("lattice_domain"));
    assert_eq!((classes.len(), classes[lattice]), (domains.len(), 0));
    let mut neighbours = vec![0; domains.len()];
    for &[a, b] in &edges {
        assert!(classes[a] != classes[b] || classes[a] == 7, "the domains {a} and {b} touch in one class");
        if a != lattice && b != lattice {
            neighbours[a] += 1;
            neighbours[b] += 1;
        }
    }
    let used: std::collections::BTreeSet<i64> = classes.iter().copied().filter(|&class| class != 0).collect();
    assert!(used.len() as i64 <= neighbours.iter().max().expect("a domain") + 1, "{used:?}");
    for pose in seen("poses").as_array().expect("the poses") {
        assert_eq!(field(pose, "contact_class"), int(classes[name(&field(pose, "domain"))]));
    }

    // Each piece's pose, copied by the number of the answer.
    let counter = field(&answer, "counter").as_i64().expect("a number") as u64;
    let (mut count, mut ids) = (0, vec![u32::MAX; NP]);
    // SAFETY: a live handle, a null or large enough buffer and a writable count.
    let copy = |counter, buffer: *mut u32, capacity, count: &mut u32| unsafe {
        m6h_observation_poses(run.host, counter, buffer, capacity, count)
    };
    assert_eq!(copy(counter, ptr::null_mut(), 0, &mut count), M6H_E_INVALID_ARGUMENT);
    assert_eq!(count as usize, NP);
    assert_eq!(copy(counter, ids.as_mut_ptr(), count - 1, &mut count), M6H_E_INVALID_ARGUMENT);
    assert!(ids.iter().all(|&id| id == u32::MAX), "a short buffer stays as it was");
    assert_eq!(copy(counter + 1, ids.as_mut_ptr(), NP as u32, &mut count), M6H_E_UNAVAILABLE);
    assert_eq!(count, 0);
    run.ok(copy(counter, ids.as_mut_ptr(), NP as u32, &mut count));
    assert_eq!((count as usize, ids.as_slice()), (NP, of.pose_ids()));
}

/// The numbers on M8's start, and on the first 40 turns of the visible start EJ4.
#[test]
fn the_numbers_are_the_kernels_own_reads() {
    let session = made("M8");
    let run = Run::empty("observed-m8");
    let mut turns = resumed(&run, &session);
    let start = poses(&mut turns);
    begin(&run, turns, &session);
    assert_the_kernels(&run, &start, 5404);
    drop(run);
    let _ = std::fs::remove_dir_all(session.parent().and_then(Path::parent).expect("the made folder"));

    let run = Run::empty("observed-40");
    let mut turns = jumbled(&run, &run.folder, 40);
    let state = poses(&mut turns);
    begin(&run, turns, Path::new(&run.folder));
    assert_the_kernels(&run, &state, state.off_lattice_count());
}

/// The frame thread beside a read of the deepest visible start: twelve times four undos, by turns without the
/// observation (a worker that fails at once) and with it. Each frame asks as the window does, reads a changed answer and
/// pumps, each timed for itself; a pump that installs a head is listed apart, since that takes long in both.
#[test]
#[ignore = "a measurement: run it alone in a release build, by name"]
fn measure_the_pump_beside_the_observation_of_a_deep_state() {
    let session = made("EJ8");
    let run = Run::empty("observed-pump");
    begin(&run, resumed(&run, &session), &session);
    let ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
    // For each side: the installing pumps, the other pumps, the questions, the changed answers.
    let mut sides: [[Vec<f64>; 4]; 2] = Default::default();
    let mut published = 0;
    for phase in 0..12 {
        let observed = phase % 2 == 1;
        let (worker, _) = watch(&run, false);
        if !observed {
            hook(&run, Arc::new(|_, _, _| Err("not observed".to_owned())));
        }
        let mut known = 0;
        for _ in 0..4 {
            run.invoke("session.undo", step_back(&run.receipt(), "undo"));
            let head = head(&run);
            let mut end = Instant::now() + Duration::from_secs(20);
            let mut done = false;
            while Instant::now() < end {
                thread::sleep(Duration::from_millis(4));
                let start = Instant::now();
                let counter = ask(&run, 56, known);
                sides[usize::from(observed)][2].push(ms(start));
                if counter != known {
                    let start = Instant::now();
                    // SAFETY: a live handle; `read` gives the buffer its size.
                    let answer = read(|buffer, size, out| unsafe { m6h_answer(run.host, buffer, size, out) });
                    sides[usize::from(observed)][3].push(ms(start));
                    known = counter;
                    let state = if observed { "complete" } else { "failed" };
                    if !done && answer.contains(&format!("\"state\":\"{state}\"")) && answer.contains(&head) {
                        done = true;
                        published += usize::from(observed);
                        // Both sides have about as many frames: a read takes some three seconds.
                        end = Instant::now() + Duration::from_secs(if observed { 1 } else { 5 });
                    }
                }
                let adopted = run.fake().adoptions.len();
                run.fake().complete();
                let start = Instant::now();
                run.ok(run.pump());
                let took = ms(start);
                sides[usize::from(observed)][usize::from(run.fake().adoptions.len() == adopted)].push(took);
            }
            assert!(done, "the state is observed");
        }
        assert_eq!(worker.started().len(), if observed { 4 } else { 0 });
    }
    assert_eq!(published, 24);
    for (observed, side) in [false, true].into_iter().zip(&mut sides) {
        for (what, times) in ["installing pumps", "other pumps", "questions", "answers read"].iter().zip(side) {
            times.sort_by(f64::total_cmp);
            let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize];
            let over = |limit: f64| times.iter().filter(|&&took| took > limit).count();
            println!(
                "observed {observed}, {} {what}: middle {:.3} ms, 99.9 % {:.3} ms, {} over 1 ms, {} over 5 ms, slowest {:.2?}",
                times.len(),
                at(0.5),
                at(0.999),
                over(1.0),
                over(5.0),
                &times[times.len().saturating_sub(8)..]
            );
        }
    }
    drop(run);
    let _ = std::fs::remove_dir_all(session.parent().and_then(Path::parent).expect("the made folder"));
}

/// The window (LiveJumble.cs) reads these answers, and its tests run without a host. So this one keeps them in
/// `tools/looklab/tests/host_observation_answers.json`, which K2P7LiveTests.cs reads, and nobody writes that file by hand.
/// After a change of an answer this command writes it anew:
///
/// `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test results kept_for`
///
/// What belongs to one run is in one form: the epoch, the session, the opening and the counter. An observation that a case
/// before it has too stands as that case's name.
#[test]
fn the_answers_are_those_kept_for_the_windows_tests() {
    const FILE: &str = "tools/looklab/tests/host_observation_answers.json";
    let mut kept: Vec<(&str, Value)> = Vec::new();
    let mut keep = |name: &'static str, answer: Value| {
        let Value::Object(mut fields) = answer else { panic!("an answer is an object") };
        fields.insert("counter".to_owned(), int(kept.len() as i64 + 1));
        if let Some(Value::Object(key)) = fields.get_mut("key") {
            key.insert("epoch".to_owned(), int(1));
            key.insert("session".to_owned(), string("one session"));
            key.insert("opening".to_owned(), string("o1"));
        }
        let same = kept.iter().find(|(_, had)| had.get("observation") == fields.get("observation"));
        if let Some((had, _)) = same.filter(|_| fields.get("observation") != Some(&Value::Null)) {
            fields.insert("observation".to_owned(), string(had));
        }
        kept.push((name, Value::Object(fields)));
    };
    keep("off", observation(&Run::empty("kept-off"), M6H_NONE));

    let run = Run::empty("kept-turned");
    let (worker, _) = watch(&run, true);
    begin(&run, jumbled(&run, &run.folder, 3), Path::new(&run.folder));
    keep("pending", observation(&run, M6H_NONE));
    worker.holds_at(&run, 1, u64::MAX);
    keep("early", observation(&run, M6H_NONE));
    worker.hold(false);
    keep("complete", settled(&run, M6H_NONE));
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![int(0)]))]));
    run.settle();
    keep("locked", observation(&run, M6H_NONE));

    let run = Run::empty("kept-undecided");
    host(&run).observation.budget = Some(1);
    begin(&run, jumbled(&run, &run.folder, 3), Path::new(&run.folder));
    keep("incomplete", settled(&run, M6H_NONE));

    let line = |(name, case): &(&str, Value)| format!("  {}: {}", string(name).canonical(), case.canonical());
    let now = format!("{{\n{}\n}}\n", kept.iter().map(line).collect::<Vec<_>>().join(",\n"));
    let file = checkout().join(FILE);
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::write(&file, now).expect("the answers are written");
        return;
    }
    let was = std::fs::read_to_string(&file).unwrap_or_default().replace('\r', "");
    assert!(
        was == now,
        "the host answers otherwise than {FILE}: write it anew (the command stands above) and run the window's tests"
    );
}

/// The window reads a picked piece's pose row, and gives each piece its tint, by the piece's number alone. So a pick, the
/// display's own array and the observation must number the pieces alike.
#[test]
fn a_pick_and_the_observation_number_the_pieces_alike() {
    let homes = &model().1.model.slot_piece;
    let geometry = GeometryInput::load(&checkout().join("assets")).expect("the geometry");
    assert_eq!((homes.len(), homes.iter().max()), (SLOTS, Some(&(NP as u32 - 1))));
    assert!(geometry.slot_piece.as_u32() == *homes, "the display and the exact model number the pieces otherwise");

    let run = Run::empty("pick-numbers");
    let mut turns = jumbled(&run, &run.folder, 3);
    let of = poses(&mut turns);
    begin(&run, turns, Path::new(&run.folder));
    let answer = settled(&run, M6H_NONE);
    let counter = field(&answer, "counter").as_i64().expect("a number") as u64;
    let (mut count, mut ids) = (0, vec![u32::MAX; NP]);
    // SAFETY: a live handle, a buffer for every piece and a writable count.
    run.ok(unsafe { m6h_observation_poses(run.host, counter, ids.as_mut_ptr(), NP as u32, &mut count) });
    run.show();
    let rows = field(&answer, "observation/poses");
    let rows = rows.as_array().expect("the poses");
    assert!(
        rows.len() > 1 && rows.iter().any(|row| field(row, "k") == Value::Null),
        "pieces that turned off the lattice"
    );
    let mut picked = 0;
    // In each pose row, stickers from the whole range of slots.
    for (id, row) in rows.iter().enumerate() {
        let own: Vec<usize> = (0..SLOTS).filter(|&slot| ids[homes[slot] as usize] as usize == id).collect();
        for &sticker in own.iter().step_by((own.len() / 5).max(1)) {
            run.fake().place(10, 20, sticker);
            let (mut ticket, mut pick) = (0, M6hPick::default());
            // SAFETY: a live handle, a writable ticket and a writable row.
            run.ok(unsafe { m6h_pick_request(run.host, 10, 20, &mut ticket) });
            run.fake().complete();
            // SAFETY: as above.
            run.ok(unsafe { m6h_pick_poll(run.host, ticket, &mut pick) });
            assert_eq!((pick.state, pick.hit, pick.sticker), (M6H_PICK_READY, 1, sticker as u32));
            // The pose row that the window reads for the picked piece is that piece's pose in the solve.
            assert_eq!(ids[pick.piece as usize] as usize, id, "sticker {sticker}");
            let k = of.pose_of(pick.piece as usize).kidx();
            assert_eq!(field(row, "k"), k.map_or(Value::Null, |k| int(k.into())), "sticker {sticker}");
            assert_eq!(pick.lattice == 1, k.is_some(), "sticker {sticker}");
            picked += 1;
        }
    }
    assert!(picked >= 5 * rows.len(), "{picked} picks");
}
