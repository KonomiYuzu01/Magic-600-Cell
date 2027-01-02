//! A solve that opens beside the frame ([`m6h_lifecycle_start`], [`m6h_lifecycle_take`]): what must never happen. The
//! worker stands still at a step that the test names until the test lets it go on, so nothing here depends on how fast
//! either side is: a call of the host's that waited for the worker would never return.
//!
//! Nor do these: a close that fails takes the opening with it, although the open solve stays; an opening that ended without
//! its solve stands in the checker's lines as a command.

mod customised;
mod frame;
pub mod leaving;
mod practice;
mod scripts;
mod things;

use super::*;
use c600_command::code::{BY_USER, CONFIRMATION_REQUIRED, LANE_FULL};
use c600_session::command_store::SessionDisk;
use c600_shell_host::lifecycle::{m6h_lifecycle_start, m6h_lifecycle_take, OpeningStep};
use c600_shell_host::results::{m6h_job_cancel, m6h_receipts, m6h_record, m6h_record_lines, M6H_JOB_OPENING};
use std::cell::{Cell, RefCell};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;

thread_local! {
    static BESIDE: Cell<bool> = const { Cell::new(false) };
    static LEAVES: RefCell<Option<Leaves>> = const { RefCell::new(None) };
}

/// While it lives, [`Run::send`] opens beside the frame whatever can, and takes it over once it stands.
pub struct Beside;

impl Beside {
    pub fn on() -> Beside {
        BESIDE.set(true);
        Beside
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        BESIDE.set(false);
    }
}

pub fn beside() -> bool {
    BESIDE.get()
}

/// The present tests of what is refused and what an opening gives, over the opening beside the frame: the same code, the
/// same words, the same answer and the same bytes on the disk.
macro_rules! over_the_worker {
    ($($test:ident)*) => { $(
        #[test]
        fn $test() {
            let _beside = Beside::on();
            super::$test();
        }
    )* };
}

over_the_worker! {
    durable_solve_reset_new_undo_and_conflicting_text
    practice_isolated_and_return_requires_confirmation
    jumble_journal_exits_and_reopens_in_its_own_mode
    refused_resume_keeps_every_byte_and_does_not_retire_the_live_solve
    a_return_from_practice_looks_at_the_folder_again
    origin_epoch_and_failed_opening_undo_leave_the_new_session_retryable
    previous_is_inspectable_but_never_an_independent_solve
    missing_previous_after_restart_refuses_local_undo
    resume_requires_an_absolute_folder_and_resolves_it_before_use
    both_resume_routes_report_a_cut_even_when_epoch_acceptance_fails
    undo_new_session_returns_to_original_folder_and_refuses_bad_origin
    torn_tail_resume_saves_recovery_copy_cuts_tail_and_reports_drop
    practice_and_inspect_work_without_lock_file_and_with_layout_redo_and_jumble
    new_session_puzzle_option_jumble_on_undo_and_failed_entry
    resume_rejects_wrong_menu_even_without_workspace_json
    a_solve_whose_journal_has_another_name_is_not_opened
    a_caller_gets_what_it_got_before
    an_accepted_resume_recovers_an_interrupted_playback_and_a_refused_one_writes_nothing
}

impl Run {
    fn start(&self, request: &Value) -> (i32, u64) {
        let (bytes, mut job) = (request.canonical(), 99);
        let code = unsafe { m6h_lifecycle_start(self.0, bytes.as_ptr(), bytes.len(), &mut job) };
        (code, job)
    }
    /// Starts the opening that `request` asks for; its number.
    fn opens(&self, request: &Value) -> u64 {
        let (code, job) = self.start(request);
        self.ok(code);
        assert_ne!(job, 0, "it opens nothing: {}", request.canonical());
        job
    }
    fn take(&self, job: u64) -> i32 {
        unsafe { m6h_lifecycle_take(self.0, job) }
    }
    /// Takes the opening `job` over as the window does, which asks again once a new solve has its place.
    fn enters(&self, job: u64) -> i32 {
        let code = self.take(job);
        if code == M6H_OK || !self.error().ends_with("the solve is getting its place") {
            return code;
        }
        self.stands();
        self.take(job)
    }
    fn pump(&self) {
        self.ok(unsafe { m6h_pump(self.0) });
    }
    /// The row of the live opening.
    fn opening(&self) -> Option<Value> {
        self.ok(unsafe { m6h_jobs(self.0) });
        let jobs = self.answer();
        let mut rows = at(&jobs, "jobs").as_array().unwrap().iter().filter(|job| at(job, "owner") == &text("opening"));
        let row = rows.next().cloned();
        assert!(rows.next().is_none(), "one solve is opened at a time");
        row
    }
    /// Pumps until the opening does not run any more: it waits, or it has its receipt.
    fn stands(&self) {
        while self.opening().is_some_and(|job| at(&job, "state") == &text("running")) {
            self.pump();
            std::thread::yield_now();
        }
    }
    /// Pumps until the opening `job` has its receipt.
    fn ends(&self, job: u64) -> Value {
        loop {
            let receipts = self.receipts(job);
            if !receipts.is_empty() {
                assert_eq!(receipts.len(), 1, "{receipts:?}");
                return receipts[0].clone();
            }
            let waits = self.opening().is_some_and(|job| at(&job, "state") == &text("waiting"));
            assert!(!waits, "a solve that should not stand waits to be taken over");
            self.pump();
            std::thread::yield_now();
        }
    }
    /// The receipts that name `job`.
    fn receipts(&self, job: u64) -> Vec<Value> {
        self.ok(unsafe { m6h_receipts(self.0, 0, ptr::null_mut()) });
        let all = self.answer();
        let mine = |receipt: &&Value| at(receipt, "job") == &Value::Int(job as i64);
        at(&all, "receipts").as_array().unwrap().iter().filter(mine).cloned().collect()
    }
    fn stop(&self, job: u64) -> bool {
        let mut cancelled = 9;
        self.ok(unsafe { m6h_job_cancel(self.0, M6H_JOB_OPENING, job, &mut cancelled) });
        cancelled == 1
    }
    /// [`Run::send`] over the worker. What the caller reads next is the answer or the words of the taking over.
    pub fn sends_beside(&self, request: &Value) -> i32 {
        // A refusal that the solver can answer left the last one waiting; these tests ask anew.
        if let Some(waits) = self.opening() {
            let job = at(&waits, "job").as_i64().unwrap() as u64;
            assert!(self.stop(job));
            // The worker takes a new solve back before the next one is opened.
            self.ends(job);
        }
        match self.start(request) {
            (M6H_OK, 0) => self.sends(request),
            (M6H_OK, job) => {
                self.stands();
                self.enters(job)
            }
            (code, _) => code,
        }
    }
}

/// The worker's steps, and where a test holds it.
#[derive(Default)]
struct Steps {
    holds: Option<OpeningStep>,
    stands: bool,
    seen: Vec<(OpeningStep, ThreadId)>,
}

/// The worker of a run's openings, which stands still at the step that a test names until the test lets it go on, or the
/// opening is told to stop.
struct Hand {
    steps: Arc<(Mutex<Steps>, Condvar)>,
    left: Receiver<()>,
}

/// Tells its channel when its thread ends.
struct Leaves(Sender<()>);

impl Drop for Leaves {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

impl Hand {
    fn on(run: &Run) -> Hand {
        Hand::with(run, |_| ())
    }

    /// The worker does `then` at each of its steps, after the hold.
    fn with(run: &Run, then: impl Fn(OpeningStep) + Send + Sync + 'static) -> Hand {
        let (steps, (leave, left)) = (Arc::<(Mutex<Steps>, Condvar)>::default(), channel());
        let theirs = Arc::clone(&steps);
        let watch = move |step: OpeningStep| {
            let (all, changed) = &*theirs;
            let mut now = all.lock().unwrap();
            now.seen.push((step, std::thread::current().id()));
            if step == OpeningStep::Stopping {
                now.stands = false;
                return changed.notify_all();
            }
            LEAVES.with_borrow_mut(|leaves| _ = leaves.get_or_insert_with(|| Leaves(leave.clone())));
            if now.holds.take_if(|name| *name == step).is_some() {
                now.stands = true;
                changed.notify_all();
                drop(changed.wait_while(now, |now| now.stands).unwrap());
            } else {
                drop(now);
            }
            then(step);
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.0 }.watch_openings(Arc::new(watch));
        Hand { steps, left }
    }

    /// Starts the opening of `request` and returns once the worker stands at `step`; the opening's number.
    fn hold(&self, run: &Run, request: &Value, step: OpeningStep) -> u64 {
        self.holds(step);
        let job = run.opens(request);
        self.stands();
        job
    }

    /// The worker will stand still when it next comes to `step`.
    fn holds(&self, step: OpeningStep) {
        *self.steps.0.lock().unwrap() = Steps { holds: Some(step), ..Steps::default() };
    }

    /// Returns once the worker stands still.
    fn stands(&self) {
        drop(self.steps.1.wait_while(self.steps.0.lock().unwrap(), |now| !now.stands).unwrap());
    }

    fn go(&self) {
        self.steps.0.lock().unwrap().stands = false;
        self.steps.1.notify_all();
    }

    /// The steps since the last hold began, and the threads that they were on.
    fn seen(&self) -> Vec<(OpeningStep, ThreadId)> {
        self.steps.0.lock().unwrap().seen.clone()
    }

    /// The steps that came after the opening was told to stop.
    fn after_the_stop(&self) -> Vec<OpeningStep> {
        let steps = self.seen().into_iter().map(|(step, _)| step);
        steps.skip_while(|step| *step != OpeningStep::Stopping).skip(1).collect()
    }
}

/// The ways to another solve that replay a journal.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Resume,
    /// Of a solve whose last append was cut off.
    Torn,
    Practice,
    /// From practice back to its solve.
    Return,
    /// An undo across the start of the open solve.
    Undo,
}
const WAYS: [Way; 5] = [Way::Resume, Way::Torn, Way::Practice, Way::Return, Way::Undo];

/// The turns of the solves that are opened here.
const TURNS: usize = 4;

/// The folder of the solve that [`ways`] leads to.
fn target(tmp: &Temp, way: Way) -> PathBuf {
    tmp.0.join(if way == Way::Practice { "practice" } else { "solve" })
}

/// Opens a solve of `run` from which `way` leads to the one in [`target`]: the request that goes there.
fn ways(tmp: &Temp, run: &Run, way: Way) -> Value {
    let (solve, other) = (tmp.0.join("solve"), tmp.0.join("other"));
    let turns = || (0..TURNS).for_each(|_| run.key());
    run.create(&solve);
    turns();
    match way {
        Way::Resume | Way::Torn => {
            run.close();
            if way == Way::Torn {
                let mut bytes = fs::read(solve.join("journal")).unwrap();
                bytes.extend_from_within(..5);
                fs::write(solve.join("journal"), bytes).unwrap();
            }
            run.create(&other);
            run.key();
            request("session.resume", json::object([("session", path(&solve)), ("menu", menu())]))
        }
        Way::Practice | Way::Return => {
            let (assets, fixture) = (repo().join("assets"), tmp.0.join("fixture"));
            let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
            let menu = menu();
            let keys = ["KeyK", "KeyJ"];
            fixture::write(kernel, &assets, Path::new(menu.as_str().unwrap()), &fixture, &keys).unwrap();
            let args = json::object([
                ("session", path(&target(tmp, Way::Practice))),
                ("fixture", path(&fixture.join("fixture.json"))),
                ("confirm", Value::Bool(true)),
            ]);
            if way == Way::Practice {
                return request("session.practice", args);
            }
            let Value::Object(mut back) = at(&run.row("session.practice", args), "practice").clone() else { panic!() };
            back.insert("confirm".into(), Value::Bool(true));
            request("session.practice", Value::Object(back))
        }
        Way::Undo => request("session.undo", step(&run.create(&other), "undo")),
    }
}

/// What is in `folder` but for the lock files, which come and go with their holders, and what a practice copy has beside
/// its place while it is made.
fn kept(folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = contents(folder);
    files.retain(|at, _| {
        let parts = at.strip_prefix(folder).unwrap().iter().map(|part| part.to_string_lossy());
        !parts.into_iter().any(|part| part.starts_with(".practice."))
    });
    files
}

fn code(receipt: &Value) -> Option<&str> {
    at(receipt, "code").as_str()
}

/// Never 1: something of a solve that is being opened is on the disk before it is taken over, or after a stop, or its
/// lock is still held then.
#[test]
fn an_opening_writes_nothing_before_it_is_taken_over_nor_after_a_stop() {
    for way in WAYS {
        let tmp = Temp::new(&format!("untouched-{way:?}"));
        let run = Run::new();
        let request = ways(&tmp, &run, way);
        let hand = Hand::on(&run);
        let (all, open) = (contents(&tmp.0), run.status());
        let points = [Some(OpeningStep::Reading), Some(OpeningStep::Replayed(2)), Some(OpeningStep::Done), None];
        for point in points {
            let job = match point {
                Some(step) => hand.hold(&run, &request, step),
                None => {
                    let job = run.opens(&request);
                    run.stands();
                    assert_eq!(at(&run.opening().unwrap(), "state"), &text("waiting"));
                    job
                }
            };
            assert!(kept(&tmp.0) == all, "{way:?} at {point:?}: something was written");
            assert!(run.stop(job));
            assert!(run.opening().is_none(), "a stopped opening is no live job");
            let receipt = run.ends(job);
            assert_eq!((at(&receipt, "outcome"), code(&receipt)), (&text("cancelled"), Some(BY_USER)));
            assert!(contents(&tmp.0) == all, "{way:?} stopped at {point:?}: something was written");
            if matches!(way, Way::Resume | Way::Torn) {
                drop(SessionDisk::existing(&target(&tmp, way)).expect("its lock is let go"));
            }
            same(&open, &run.status());
            // Too late: the taking over is told why, and changes nothing.
            assert_eq!(run.take(job), M6H_E_SESSION);
            assert!(run.error().contains(BY_USER), "{}", run.error());
            assert!(contents(&tmp.0) == all, "{way:?} after {point:?}: a late taking over wrote");
        }
        let job = run.opens(&request);
        run.stands();
        run.ok(run.enters(job));
        assert_ne!(at(&run.answer(), "session"), at(&open, "session"), "{way:?}");
        assert_eq!(run.receipts(job).len(), 1);
    }
}

/// Never 2: the solve that is taken over is not the one that was asked for: another opening came between, or a stopped or
/// replaced one takes effect after all.
#[test]
fn only_the_solve_that_was_asked_for_is_taken_over() {
    let tmp = Temp::new("asked");
    let run = Run::new();
    let folder = |name: &str| tmp.0.join(name);
    for name in ["a", "b"] {
        run.create(&folder(name));
        run.key();
        run.close();
    }
    run.create(&folder("before"));
    let open = run.create(&folder("open"));
    let hand = Hand::on(&run);
    let resume = |name| request("session.resume", json::object([("session", path(&folder(name))), ("menu", menu())]));
    let first = hand.hold(&run, &resume("a"), OpeningStep::Replayed(1));
    let all = contents(&tmp.0);
    let practice = json::object([
        ("session", path(&folder("copy"))),
        ("fixture", path(&folder("none"))),
        ("confirm", Value::Bool(true)),
    ]);
    let busy = |what: &str| {
        assert!(run.error().contains(LANE_FULL), "{what}: {}", run.error());
        assert!(contents(&tmp.0) == all, "{what}");
        same(&open, &run.status());
    };
    for request in [
        resume("b"),
        request("session.new", new_args(&folder("new"))),
        request("session.reset", reset_args(&open)),
        request("session.practice", practice),
        request("session.undo", step(&open, "undo")),
    ] {
        assert_eq!(run.sends(&request), M6H_E_SESSION, "{}", request.canonical());
        busy(&request.canonical());
    }
    for request in [resume("b"), request("session.undo", step(&open, "undo"))] {
        assert_eq!(run.start(&request), (M6H_E_SESSION, 0));
        busy(&request.canonical());
    }
    let undo = "Ctrl+KeyZ";
    let mut key = M6hKey::default();
    assert_eq!(unsafe { m6h_key_down(run.0, undo.as_ptr(), undo.len(), 0, &mut key) }, M6H_E_SESSION);
    busy(undo);
    assert_eq!(run.take(first), M6H_E_SESSION);
    busy("a taking over before the solve stands");
    assert_eq!(run.take(first + 1), M6H_E_INVALID_ARGUMENT);

    // The worker has the whole solve and is stopped before it hands it back.
    assert!(run.stop(first));
    run.ends(first);
    let late = hand.hold(&run, &resume("a"), OpeningStep::Done);
    assert!(run.stop(late));
    assert_eq!(at(&run.ends(late), "outcome"), &text("cancelled"));
    let second = run.opens(&resume("b"));
    for old in [first, late] {
        assert_ne!(run.take(old), M6H_OK);
    }
    run.stands();
    for old in [first, late] {
        assert_ne!(run.take(old), M6H_OK, "an old number took the new solve over");
        same(&open, &run.status());
    }
    run.ok(run.take(second));
    assert_eq!(at(&run.answer(), "folder"), &path(&folder("b")));
    for (job, outcome) in [(first, "cancelled"), (late, "cancelled"), (second, "committed")] {
        let receipts = run.receipts(job);
        assert_eq!((receipts.len(), at(&receipts[0], "outcome")), (1, &text(outcome)));
    }
    run.close();
}

/// Never 2, too: the solve that is taken over is not the one that the worker replayed, since another program changed its
/// journal meanwhile. Nothing is written then, no step of the way there in the open solve either. Windows lets nobody change
/// it ([`c600_session::disk::Mark`]).
#[test]
fn a_solve_that_changed_since_the_replay_is_taken_over_on_no_way() {
    for way in [Way::Resume, Way::Torn, Way::Return, Way::Undo] {
        let tmp = Temp::new(&format!("changed-{way:?}"));
        let run = Run::new();
        let request = ways(&tmp, &run, way);
        let (open, journal) = (run.status(), target(&tmp, way).join("journal"));
        let whole = fs::read(&journal).unwrap();
        let job = run.opens(&request);
        run.stands();
        let mut changed = whole.clone();
        let last = changed.len() - 30;
        changed[last] ^= 1;
        if fs::write(&journal, changed).is_err() {
            assert!(run.stop(job));
            continue;
        }
        let all = contents(&tmp.0);
        assert_eq!(run.take(job), M6H_E_SESSION, "{way:?}");
        assert!(run.error().contains("the journal changed while it was being opened"), "{way:?}: {}", run.error());
        assert!(contents(&tmp.0) == all, "{way:?}: something was written");
        same(&open, &run.status());
        fs::write(&journal, whole).unwrap();
        let job = run.opens(&request);
        run.stands();
        run.ok(run.enters(job));
        assert_ne!(at(&run.answer(), "session"), at(&open, "session"), "{way:?}");
    }
}

/// Never 3: something that the solver did in the open solve while the other one was being opened is lost, or the open
/// solve is asked as it was at the request.
#[test]
fn what_the_solver_does_meanwhile_is_kept_and_asked_at_the_taking_over() {
    for way in [Way::Resume, Way::Practice, Way::Return, Way::Undo] {
        let tmp = Temp::new(&format!("meanwhile-{way:?}"));
        let run = Run::new();
        let request = ways(&tmp, &run, way);
        let hand = Hand::on(&run);
        let job = hand.hold(&run, &request, OpeningStep::Replayed(2));
        // A turn, a save of the inventory and a text, all after the request.
        let first = run.status();
        run.key();
        let revision = at(&run.status(), "revision").clone();
        let Value::Object(mut inventory) = at(&run.status(), "inventory").clone() else { panic!() };
        inventory.insert("preferences".into(), text("later"));
        let save = json::object([("revision", revision), ("inventory", Value::Object(inventory))]).canonical();
        run.ok(unsafe { m6h_session_inventory(run.0, save.as_ptr(), save.len()) });
        let draft = run.draft();
        let left = run.status();
        assert_ne!(at(&first, "revision/digest"), at(&left, "revision/digest"));
        hand.go();
        run.stands();
        assert_eq!(run.take(job), M6H_E_SESSION, "{way:?}");
        assert!(run.error().contains(CONFIRMATION_REQUIRED), "{}", run.error());
        run.drafted(&draft);
        same(&left, &run.status());
        assert_eq!(at(&run.opening().unwrap(), "state"), &text("waiting"));
        assert!(run.receipts(job).is_empty());
        run.discard(&draft);
        // A key that is not routed yet is the open solve's too.
        let key = "KeyJ";
        run.ok(unsafe { m6h_key_post(run.0, key.as_ptr(), key.len(), 0, 0, 0, 0, &mut 0) });
        let taken = run.enters(job);
        let (words, answer) = (run.error(), (taken == M6H_OK).then(|| run.answer()));
        if way == Way::Undo {
            // The undo named the start of the solve, which is no longer its newest action.
            assert_eq!(taken, M6H_E_SESSION);
            assert_eq!(run.sends(&request), M6H_E_SESSION);
            assert_eq!(words, run.error());
            let receipt = &run.receipts(job)[0];
            assert_eq!((at(receipt, "outcome"), at(receipt, "message")), (&text("refused"), &text(&words)));
        } else {
            assert_eq!(taken, M6H_OK, "{way:?}: {words}");
        }
        if way == Way::Practice {
            assert_eq!(at(answer.as_ref().unwrap(), "inventory/preferences"), &text("later"));
        }
        run.close();
        let folder = PathBuf::from(at(&left, "folder").as_str().unwrap());
        let again = run.resume(&folder);
        for field in ["session", "workspace", "inventory"] {
            assert_eq!(at(&left, field), at(&again, field), "{way:?} {field}");
        }
        let turns = |status: &Value| at(status, "mechanical/cursor").as_i64().unwrap();
        assert_eq!((turns(&left), turns(&again)), (turns(&first) + 1, turns(&first) + 2), "{way:?}");
        run.close();
    }
}

/// `request` with the solver's yes to lose the texts that are unsaved now.
fn agreed(run: &Run, request: &Value) -> Value {
    let Value::Object(mut asked) = request.clone() else { panic!("a request") };
    asked.insert("gives_up".into(), json::parse(run.expected(None).as_bytes()).unwrap());
    Value::Object(asked)
}

/// The request of a taking over.
fn take(job: u64) -> Value {
    json::object([("take", Value::Int(job as i64))])
}

/// Never: a text that the solver agreed to lose goes before the other solve stands. Whatever write of the switch fails, by
/// each way that the window goes, the open solve stays with its text, and it goes with the switch.
#[test]
fn an_agreed_text_goes_with_the_switch_and_no_earlier() {
    for beside in [true, false] {
        for way in ["resume", "torn", "rescue", "new", "fixture", "return"] {
            // A new solve has no opening beside the frame.
            if beside && way == "new" {
                continue;
            }
            let tmp = Temp::new(&format!("agreed-{way}-{beside}"));
            let (run, other) = (Run::new(), tmp.0.join("other"));
            run.create(&other);
            run.key();
            run.key();
            run.close();
            let mut journal = fs::read(other.join("journal")).unwrap();
            if way == "torn" {
                journal.extend_from_slice(&journal[..5].to_vec());
            }
            if way == "rescue" {
                let end = journal.len() - 45;
                journal[end] ^= 1;
            }
            fs::write(other.join("journal"), journal).unwrap();
            let solve = tmp.0.join("solve");
            run.create(&solve);
            run.key();
            let asked = |n: usize| {
                let place = tmp.0.join(format!("made-{n}"));
                match way {
                    "resume" | "torn" => {
                        request("session.resume", json::object([("session", path(&other)), ("menu", menu())]))
                    }
                    "rescue" => {
                        let whole = json::object([("inspect", path(&other)), ("whole", Value::Bool(true))]);
                        let steps = at(&run.request(whole), "whole/steps").clone();
                        let yes = [
                            ("from", path(&other)),
                            ("session", path(&place)),
                            ("steps", steps),
                            ("confirm", Value::Bool(true)),
                        ];
                        request("session.rescue", json::object(yes))
                    }
                    "new" => request("session.new", new_args(&place)),
                    "fixture" => practice::copy(&place, false),
                    _ => practice::back(&run.status()),
                }
            };
            if way == "return" {
                run.request(practice::copy(&tmp.0.join("copy"), false));
                run.key();
            }
            let draft = run.draft();
            let mut failed = 0;
            for n in 1.. {
                let (before, request) = (run.status(), asked(n));
                // The first writes fail as on a full disk, and then the one that opens the new solve's journal.
                let sync = n == 1;
                let job = beside.then(|| {
                    let job = run.opens(&request);
                    run.stands();
                    job
                });
                let mut code = M6H_OK;
                let mut switch = || {
                    code = match job {
                        Some(job) => {
                            let code = run.sends(&agreed(&run, &take(job)));
                            if code == M6H_E_SESSION && run.error().ends_with("the solve is getting its place") {
                                run.stands();
                                run.sends(&agreed(&run, &take(job)))
                            } else {
                                code
                            }
                        }
                        None => run.sends(&agreed(&run, &request)),
                    }
                };
                if sync {
                    c600_session::command_store::fail_journal_sync(1, false);
                    switch();
                    c600_session::command_store::fail_journal_sync(0, false);
                } else {
                    crate::on_a_full_disk(n - 1, switch);
                }
                if code == M6H_OK {
                    assert_ne!(at(&run.answer(), "session"), at(&before, "session"));
                    break;
                }
                assert!(!run.error().contains("unsaved documents"), "{way} {n}: {}", run.error());
                failed += 1;
                same(&before, &run.status());
                run.drafted(&draft);
            }
            assert!(failed > 0, "{way} {beside}: no write of it can fail");
            // The text is over: it does not come back with its solve.
            run.close();
            let back = if way == "return" { tmp.0.join("copy") } else { solve };
            run.resume(&back);
            assert_eq!(json::parse(run.expected(None).as_bytes()).unwrap().get("unsaved"), Some(&Value::Array(vec![])));
            run.close();
        }
    }
}

/// Never: a yes takes a text that it did not name, as it is now.
#[test]
fn a_yes_is_to_the_texts_that_it_named() {
    let tmp = Temp::new("agreed-other");
    let run = Run::new();
    run.create(&tmp.0.join("other"));
    run.close();
    run.create(&tmp.0.join("solve"));
    let none = run.expected(None);
    let draft = run.draft();
    let resume = request("session.resume", json::object([("session", path(&tmp.0.join("other"))), ("menu", menu())]));
    let yes = run.expected(None);
    let with = |gives: &str| {
        let Value::Object(mut asked) = resume.clone() else { unreachable!() };
        asked.insert("gives_up".into(), json::parse(gives.as_bytes()).unwrap());
        Value::Object(asked)
    };
    let other = yes.replace("\"edit\":", "\"edit\":9");
    let closed = yes.replace("\"opening\":\"", "\"opening\":\"x");
    for gives in [&none, &other, &closed] {
        assert_ne!(gives, &yes);
        assert_eq!(run.sends(&with(gives)), M6H_E_SESSION, "{gives}");
        assert!(run.error().contains("unsaved documents (1): save or close them first"), "{}", run.error());
        run.drafted(&draft);
    }
    // A yes that says nothing, and one without a switch.
    for wrong in [with("{}"), with("[]"), json::object([("gives_up", json::parse(yes.as_bytes()).unwrap())])] {
        assert_eq!(run.sends(&wrong), M6H_E_INVALID_ARGUMENT, "{}", wrong.canonical());
        run.drafted(&draft);
    }
    // One that was refused stays for no later request.
    let gone = request("session.resume", json::object([("session", path(&tmp.0.join("gone"))), ("menu", menu())]));
    let job = run.opens(&resume);
    run.stands();
    assert_eq!(run.sends(&agreed(&run, &gone)), M6H_E_SESSION);
    assert!(!run.error().contains(CONFIRMATION_REQUIRED), "{}", run.error());
    assert_eq!(run.take(job), M6H_E_SESSION);
    assert!(run.error().contains(CONFIRMATION_REQUIRED), "{}", run.error());
    assert!(run.stop(job));
    run.ends(job);
    assert_eq!(run.sends(&resume), M6H_E_SESSION);
    assert!(run.error().contains(CONFIRMATION_REQUIRED), "{}", run.error());
    run.drafted(&draft);
    // What was saved or closed since is not lost any more.
    run.discard(&draft);
    run.ok(run.sends(&with(&yes)));
    run.close();
}

/// Never 4: a folder is opened twice, or the open solve's own is replayed while it is written.
#[test]
fn a_folder_is_opened_once() {
    let tmp = Temp::new("once");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    let own = request_of(&tmp.0.join("other"));
    let open = run.status();
    let own_words = (run.sends(&own), run.error());
    assert!(own_words.1.contains("locked"), "{}", own_words.1);
    let job = run.opens(&own);
    let receipt = run.ends(job);
    assert_eq!((at(&receipt, "outcome"), at(&receipt, "message")), (&text("refused"), &text(&own_words.1)));
    assert_eq!((run.take(job), run.error()), own_words);
    same(&open, &run.status());
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &request, OpeningStep::Replayed(1));
    let other = Run::new();
    let locked = |when: &str| {
        assert_eq!(other.sends(&request), M6H_E_SESSION, "{when}");
        assert!(other.error().contains("locked"), "{when}: {}", other.error());
    };
    locked("while it is replayed");
    hand.go();
    run.stands();
    locked("while it waits");
    run.ok(run.take(job));
    locked("once it is open");
    run.key();
    run.close();
    other.ok(other.sends(&request));
    other.close();
}

fn request_of(folder: &Path) -> Value {
    request("session.resume", json::object([("session", path(folder)), ("menu", menu())]))
}

/// Never 5: the end of the session or of the program hangs on an opening, leaves its lock, or lets it write afterwards.
#[test]
fn the_end_of_the_session_or_of_the_host_ends_an_opening() {
    for (way, closes) in WAYS.map(|way| (way, false)).into_iter().chain([(Way::Resume, true), (Way::Practice, true)]) {
        let tmp = Temp::new(&format!("end-{way:?}-{closes}"));
        let run = Run::new();
        let request = ways(&tmp, &run, way);
        let hand = Hand::on(&run);
        let folder = target(&tmp, way);
        let of = |folder: &Path| if folder.exists() { contents(folder) } else { Default::default() };
        let before = of(&folder);
        let job = hand.hold(&run, &request, OpeningStep::Replayed(2));
        if closes {
            // Unsaved documents keep the session, and with it the opening.
            let draft = run.draft();
            assert!(run.stays().contains(CONFIRMATION_REQUIRED), "{}", run.error());
            assert_eq!(at(&run.opening().unwrap(), "state"), &text("running"));
            run.discard(&draft);
            run.close();
            assert_eq!(at(&run.ends(job), "outcome"), &text("cancelled"));
        }
        drop(run);
        // No transaction after the stop, and the thread had ended when the host's end came back.
        assert_eq!(hand.after_the_stop(), [OpeningStep::Done], "{way:?}");
        assert!(hand.left.try_recv().is_ok(), "{way:?}: the worker outlives its host");
        assert!(of(&folder) == before, "{way:?}: the opening wrote");
        let mut names = fs::read_dir(&tmp.0).unwrap().map(|entry| entry.unwrap().file_name());
        let beside = names.any(|name| name.to_string_lossy().starts_with('.'));
        assert!(!beside, "{way:?}: a folder is left beside its place");
        if way != Way::Practice {
            drop(SessionDisk::existing(&folder).expect("its lock is let go"));
        }
    }
}

/// Never: a close that fails ends the opening all the same, so that the solver, whose solve is still open, has lost the
/// other one without a word.
#[test]
fn a_close_that_fails_leaves_the_opening() {
    let tmp = Temp::new("close-fails");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &request, OpeningStep::Replayed(2));
    let (inventory, before) = (tmp.0.join("other/workspace.json"), run.status());
    let whole = fs::read(&inventory).unwrap();
    fs::write(&inventory, b"{").unwrap();
    assert!(run.stays().contains("inventory"), "{}", run.error());
    fs::write(&inventory, whole).unwrap();
    same(&before, &run.status());
    assert_eq!(at(&run.opening().expect("the opening goes on"), "state"), &text("running"));
    assert!(run.receipts(job).is_empty());
    hand.go();
    run.stands();
    run.ok(run.take(job));
    assert_eq!(at(&run.answer(), "folder"), &path(&target(&tmp, Way::Resume)));
    run.close();
}

/// Never: the checker has a line of an opening that ended without its solve, as of a command that has no number.
#[test]
fn an_ended_opening_is_no_command() {
    let tmp = Temp::new("no-command");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    run.ok(unsafe { m6h_record(run.0, 1) });
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &request, OpeningStep::Replayed(1));
    assert!(run.stop(job));
    hand.go();
    assert_eq!(at(&run.ends(job), "outcome"), &text("cancelled"));
    run.key();
    run.close();
    run.ok(unsafe { m6h_record_lines(run.0, ptr::null_mut()) });
    let lines = run.answer();
    let commands = lines.as_array().unwrap().iter().map(|line| at(line, "receipt/command"));
    let commands: Vec<_> = commands.collect();
    assert!(!commands.is_empty() && commands.iter().all(|command| command.as_str().is_some()), "{commands:?}");
}

/// Never 6: an opening that got a number has no receipt, or more than one, or its failure leaves the host unusable.
#[test]
fn every_opening_ends_in_one_receipt_and_the_next_one_opens() {
    let tmp = Temp::new("receipts");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    let (all, open) = (contents(&tmp.0), run.status());
    let refused = |job: u64, words: &str| {
        let receipt = run.ends(job);
        assert_eq!((at(&receipt, "outcome"), at(&receipt, "row")), (&text("refused"), &text("session.resume")));
        let message = at(&receipt, "message").as_str().unwrap().to_owned();
        assert!(message.contains(words), "{message}");
        assert_eq!((run.take(job), run.error()), (M6H_E_SESSION, message));
        assert_eq!(run.receipts(job).len(), 1);
        assert!(contents(&tmp.0) == all, "{words}");
        same(&open, &run.status());
    };
    // A panic in the replay, and one that takes the thread.
    for (step, words) in [(OpeningStep::Replayed(1), "panicked"), (OpeningStep::Done, "thread")] {
        let armed = Mutex::new(true);
        let _hand = Hand::with(&run, move |now| {
            if now == step && std::mem::take(&mut *armed.lock().unwrap_or_else(|e| e.into_inner())) {
                panic!("on purpose, at {now:?}");
            }
        });
        refused(run.opens(&request), words);
    }
    let journal = tmp.0.join("solve/journal");
    let whole = fs::read(&journal).unwrap();
    let mut damaged = whole.clone();
    let interior = damaged.len() - 40;
    damaged[interior] ^= 1;
    fs::write(&journal, &damaged).unwrap();
    let job = run.opens(&request);
    let receipt = run.ends(job);
    assert!(at(&receipt, "message").as_str().unwrap().contains("damaged"));
    fs::write(&journal, whole).unwrap();
    let job = run.opens(&request);
    run.stands();
    assert!(run.receipts(job).is_empty(), "a solve that waits has no receipt yet");
    run.ok(run.take(job));
    let taken = run.answer();
    let receipts = run.receipts(job);
    assert_eq!(receipts.len(), 1);
    for (field, value) in [("outcome", "committed"), ("source", "session"), ("row", "session.resume")] {
        assert_eq!(at(&receipts[0], field), &text(value));
    }
    assert_eq!(at(&receipts[0], "opening"), at(&taken, "opening"));
    assert_eq!(at(&receipts[0], "command"), at(&taken, "receipt/command"));
    run.close();
}

/// A handle that never had a solve open opens one beside its frames, and tells of a refusal with every field in its form.
#[test]
fn a_start_without_an_open_solve_opens_one_too() {
    let tmp = Temp::new("first");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    run.close();
    drop(run);
    let run = Run::new();
    let job = run.opens(&request_of(&tmp.0.join("nowhere")));
    let receipt = run.ends(job);
    assert_eq!(at(&receipt, "outcome"), &text("refused"));
    assert!(at(&receipt, "after").as_object().is_some());
    let job = run.opens(&request);
    run.stands();
    run.ok(run.take(job));
    assert_eq!(at(&run.answer(), "folder"), &path(&tmp.0.join("solve")));
    run.close();
}

/// Never 7: a damaged or foreign solve is refused with another code, with other words or less strictly than by the direct
/// call. The present refusal tests run over both forms above; this compares the words of each refusal letter by letter.
#[test]
fn a_refusal_has_the_words_of_the_direct_call() {
    use c600_session::journal::{frame, scan};
    let tmp = Temp::new("words");
    let run = Run::new();
    let good = ways(&tmp, &run, Way::Resume);
    let solve = tmp.0.join("solve");
    let (journal, inventory) = (solve.join("journal"), solve.join("workspace.json"));
    let (bytes, listed) = (fs::read(&journal).unwrap(), fs::read(&inventory).unwrap());
    let open = run.status();
    let compare = |what: &str, request: &Value, words: &str| {
        let before = contents(&tmp.0);
        let direct = (run.sends(request), run.error());
        assert_ne!(direct.0, M6H_OK, "{what}");
        assert!(direct.1.contains(words), "{what}: {}", direct.1);
        let (code, job) = run.start(request);
        if code == M6H_OK {
            let receipt = run.ends(job);
            assert_eq!(at(&receipt, "message"), &text(&direct.1), "{what}");
            assert_eq!((run.take(job), run.error()), direct, "{what}");
        } else {
            assert_eq!((code, run.error(), job), (direct.0, direct.1, 0), "{what}");
        }
        assert!(contents(&tmp.0) == before, "{what}");
        same(&open, &run.status());
    };
    let edited = |record: usize, part: Option<&str>, field: &str, value: &str| {
        let mut payloads = scan(&bytes).payloads;
        let index = record.min(payloads.len() - 1);
        let Value::Object(mut fields) = json::parse(&payloads[index]).unwrap() else { panic!() };
        match part {
            None => _ = fields.insert(field.into(), text(value)),
            Some(part) => {
                let Value::Object(inner) = fields.get_mut(part).unwrap() else { panic!() };
                inner.insert(field.into(), text(value));
            }
        }
        payloads[index] = Value::Object(fields).canonical().into_bytes();
        payloads.iter().flat_map(|p| frame(p)).collect::<Vec<_>>()
    };
    let zeros = "0".repeat(64);
    let mut flipped = bytes.clone();
    let interior = flipped.len() - 40;
    flipped[interior] ^= 1;
    for (what, damaged, words) in [
        ("a flipped byte", flipped, "damaged"),
        ("no journal", Vec::new(), ""),
        ("another format", edited(0, None, "format", "future"), "unsupported command session format"),
        ("another profile", edited(0, None, "profile", "research"), "profile"),
        ("another model", edited(0, Some("identity"), "model_id", &zeros), ""),
        ("another end", edited(usize::MAX, Some("transaction"), "post", &zeros), ""),
    ] {
        fs::write(&journal, damaged).unwrap();
        compare(what, &good, words);
    }
    fs::write(&journal, &bytes).unwrap();
    for (what, damaged) in [("a torn inventory", listed[..9].to_vec()), ("no object", b"{}".to_vec())] {
        fs::write(&inventory, damaged).unwrap();
        compare(what, &good, "inventory");
    }
    fs::remove_file(&inventory).unwrap();
    compare("no inventory", &good, "missing session inventory");
    fs::write(&inventory, &listed).unwrap();
    let lock = SessionDisk::existing(&solve).unwrap();
    compare("a lock", &good, "locked");
    drop(lock);
    let args = |folder: &str, menu: Value| json::object([("session", text(folder)), ("menu", menu)]);
    let row = |args: Value| request("session.resume", args);
    compare("a folder that is not there", &row(args(tmp.0.join("none").to_str().unwrap(), menu())), "");
    compare("a relative folder", &row(args("solve", menu())), "absolute");
    compare("another menu", &row(args(solve.to_str().unwrap(), menu_b())), "menu");
    compare("no menu file", &row(args(solve.to_str().unwrap(), text("nothing.json"))), "");
    compare("an unknown argument", &row(json::object([("folder", path(&solve))])), "unknown lifecycle argument");
    compare("an unknown row", &request("session.other", json::object([])), "unknown lifecycle row");
    let ask = request("session.practice", json::object([("session", path(&tmp.0.join("copy")))]));
    compare("no confirmation", &ask, CONFIRMATION_REQUIRED);
    let copy = [("session", path(&tmp.0.join("copy"))), ("fixture", path(&inventory)), ("confirm", Value::Bool(true))];
    compare("a practice start of no fixture", &request("session.practice", json::object(copy)), "");
    run.close();
}

/// Never 8, and the reason of it all: the host's thread waits for the replay, in a frame or in the taking over.
#[test]
fn the_frame_goes_on_and_the_taking_over_replays_nothing() {
    let tmp = Temp::new("frame");
    let run = Run::new();
    let request = ways(&tmp, &run, Way::Resume);
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &request, OpeningStep::Reading);
    assert_eq!(at(&run.opening().unwrap(), "progress"), &Value::Null, "nothing is counted yet");
    hand.go();
    run.stands();
    assert!(run.stop(job));
    run.ends(job);
    let job = hand.hold(&run, &request, OpeningStep::Replayed(2));
    // Every one of these calls comes back while the worker stands.
    let row = run.opening().unwrap();
    assert_eq!(at(&row, "job"), &Value::Int(job as i64));
    assert_eq!((at(&row, "state"), at(&row, "row")), (&text("running"), &text("session.resume")));
    let whole = TURNS as i64 + 1;
    assert_eq!(at(&row, "progress"), &json::object([("done", Value::Int(2)), ("total", Value::Int(whole))]));
    for _ in 0..3 {
        run.key();
        run.pump();
        run.ok(unsafe { m6h_frame(run.0, &mut M6hFrame::default()) });
    }
    hand.go();
    run.stands();
    let before = hand.seen();
    let ours = std::thread::current().id();
    assert!(before.iter().all(|(_, thread)| *thread != ours && *thread == before[0].1), "{before:?}");
    let replayed = (0..=whole as u64).map(OpeningStep::Replayed);
    let steps: Vec<_> = before.iter().map(|(step, _)| *step).collect();
    let all: Vec<_> = [OpeningStep::Reading].into_iter().chain(replayed).chain([OpeningStep::Done]).collect();
    assert_eq!(steps, all);
    run.ok(run.take(job));
    run.pump();
    run.ok(unsafe { m6h_frame(run.0, &mut M6hFrame::default()) });
    assert_eq!(hand.seen(), before, "the taking over replayed");
    run.close();
}

/// What replays nothing gets no number, and the direct call does it.
#[test]
fn a_row_that_replays_nothing_gets_no_number() {
    let tmp = Temp::new("nothing");
    let run = Run::new();
    let open = run.create(&tmp.0.join("a"));
    let new = request("session.new", new_args(&tmp.0.join("b")));
    assert_eq!(run.start(&new), (M6H_OK, 0));
    assert!(!tmp.0.join("b").exists());
    assert_eq!(run.start(&request("session.reset", reset_args(&open))), (M6H_OK, 0));
    run.key();
    let undo = request("session.undo", step(&run.status(), "undo"));
    assert_eq!(run.start(&undo), (M6H_OK, 0));
    run.ok(run.sends(&undo));
    same_state(&open, &{
        let mut now = run.status();
        // A turn that was undone stays to be done again.
        if let (Value::Object(now), Some(moves)) = (&mut now, open.get("mechanical")) {
            now.insert("mechanical".into(), moves.clone());
        }
        now
    });
    run.close();
}
