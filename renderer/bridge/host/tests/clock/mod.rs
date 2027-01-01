//! Shared timing helpers for bridge tests (`host` and `editor`):
//! - Form 1 ("it did not wait"): [`Gate`] holds a worker or lock-holding thread until after the call returns, with a
//!   bounded guard so a waiting call fails cleanly instead of hanging and a panicking test never strands a thread.
//! - Form 2 ("it is cheap"): [`assert_cheaper_than`] compares interleaved minimum timings by a wide factor.
//! - Form 3 ("it ends"): [`GUARD`], [`wait_until`], and [`recv_before`] give one generous hang guard with the last state.
//!
//! Where the program itself gives up or ends something after a time, a guard proves nothing, because that time ends the
//! wait as well. [`Patient`] takes it away for a lock, and `ShellHost::watch_run_deadline` for a run.

#![allow(dead_code)]

use std::cell::RefCell;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Generous hang guard shared by all polling and channel waits ("it ends").
pub const GUARD: Duration = Duration::from_secs(300);

/// Guard for a held [`Gate`]: long enough that a non-waiting call (including opening a model under heavy load) finishes
/// even on a busy machine, short enough that a call which actually waits on the gate unblocks and fails cleanly instead
/// of hanging.
pub const GATE_GUARD: Duration = Duration::from_secs(60);

#[derive(Default)]
struct GateState {
    arrived: usize,
    open: bool,
    timed_out: bool,
}

/// Form 1 ("it did not wait"): holds the other side at a gate that opens only after the call under test returns.
/// Dropping a `Gate` (including during unwind) always opens it so no worker thread is stranded.
pub struct Gate {
    inner: Arc<(Mutex<GateState>, Condvar)>,
}

/// Worker-side pass paired with a [`Gate`].
#[derive(Clone)]
pub struct GatePass {
    inner: Arc<(Mutex<GateState>, Condvar)>,
}

/// A helper thread holding a resource (such as an OS file lock) behind a [`Gate`].
pub struct HeldThread {
    inner: Arc<(Mutex<GateState>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl Gate {
    pub fn new() -> (Gate, GatePass) {
        let inner = Arc::new((Mutex::new(GateState::default()), Condvar::new()));
        (Gate { inner: Arc::clone(&inner) }, GatePass { inner })
    }

    /// How often the worker has reached the gate so far.
    pub fn arrived(&self) -> usize {
        self.inner.0.lock().unwrap_or_else(|e| e.into_inner()).arrived
    }

    /// Waits up to [`GUARD`] for the worker to reach the gate at least once.
    #[track_caller]
    pub fn wait_arrived(&self, what: &str) {
        self.wait_arrivals(1, what);
    }

    /// Waits up to [`GUARD`] for the worker to reach the gate `count` times.
    #[track_caller]
    pub fn wait_arrivals(&self, count: usize, what: &str) {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + GUARD;
        while st.arrived < count {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                panic!(
                    "waited {GUARD:?} for {what}; last state: arrived={}, open={}, timed_out={}",
                    st.arrived, st.open, st.timed_out
                );
            };
            let (guard, wait) = cv.wait_timeout(st, rem).unwrap_or_else(|e| e.into_inner());
            st = guard;
            if wait.timed_out() && st.arrived < count {
                panic!(
                    "waited {GUARD:?} for {what}; last state: arrived={}, open={}, timed_out={}",
                    st.arrived, st.open, st.timed_out
                );
            }
        }
    }

    /// Runs `call` while the gate stays closed, then verifies the gate did not time out while `call` ran.
    #[track_caller]
    pub fn check_call<T>(&self, what: &str, call: impl FnOnce() -> T) -> T {
        let out = call();
        let st = self.inner.0.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!st.timed_out, "{what}: call waited until the gate's {GATE_GUARD:?} guard expired");
        out
    }

    /// Runs `call` while the gate is closed, then opens the gate and asserts `call` did not wait for it.
    #[track_caller]
    pub fn did_not_wait<T>(&self, what: &str, call: impl FnOnce() -> T) -> T {
        let out = call();
        self.release(what);
        out
    }

    /// Opens the gate and asserts the blocker had not already timed out before this call.
    #[track_caller]
    pub fn release(&self, what: &str) {
        let waited = open_gate(&self.inner);
        assert!(!waited, "{what}: call waited until the gate's {GATE_GUARD:?} guard expired");
    }

    /// Opens the gate without asserting (for tests that only need a bounded, panic-safe worker hold).
    pub fn open(&self) {
        open_gate(&self.inner);
    }

    /// Runs `setup` on a helper thread, holds its returned value while `pass.block()` waits, and waits until the
    /// resource is held before returning.
    #[track_caller]
    pub fn hold_resource<R: 'static>(
        &self,
        pass: GatePass,
        what: &str,
        setup: impl FnOnce() -> R + Send + 'static,
    ) -> HeldThread {
        let thread = thread::spawn(move || {
            let resource = setup();
            pass.block();
            drop(resource);
        });
        self.wait_arrived(what);
        HeldThread { inner: Arc::clone(&self.inner), thread: Some(thread) }
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        open_gate(&self.inner);
    }
}

impl GatePass {
    /// Signals arrival at the gate and blocks until the gate opens or [`GATE_GUARD`] expires.
    pub fn block(&self) {
        let (lock, cv) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.arrived += 1;
        cv.notify_all();
        let deadline = Instant::now() + GATE_GUARD;
        // A gate that ran out holds nobody again: the test has failed.
        while !st.open && !st.timed_out {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                st.timed_out = true;
                cv.notify_all();
                return;
            };
            let (guard, wait) = cv.wait_timeout(st, rem).unwrap_or_else(|e| e.into_inner());
            st = guard;
            if wait.timed_out() && !st.open {
                st.timed_out = true;
                cv.notify_all();
                return;
            }
        }
    }
}

impl HeldThread {
    /// Opens the gate, joins the helper thread, and asserts the gate did not time out before release.
    #[track_caller]
    pub fn release(mut self, what: &str) {
        let waited = open_gate(&self.inner);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("gate helper thread did not panic");
        }
        assert!(!waited, "{what}: call waited until the gate's {GATE_GUARD:?} guard expired");
    }
}

impl Drop for HeldThread {
    fn drop(&mut self) {
        open_gate(&self.inner);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn open_gate(inner: &(Mutex<GateState>, Condvar)) -> bool {
    let (lock, cv) = inner;
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    let waited = st.timed_out;
    st.open = true;
    cv.notify_all();
    waited
}

/// Holds a worker until the test sends on `go`. A hold that runs out is kept in `ran_out`: the call that waited for the
/// worker comes back then, and must not pass for one that did not wait ([`assert_held`]).
pub fn hold(go: &mpsc::Receiver<()>, ran_out: &AtomicBool) {
    if go.recv_timeout(GUARD) == Err(mpsc::RecvTimeoutError::Timeout) {
        ran_out.store(true, Ordering::SeqCst);
    }
}

/// Fails when a hold ran out, unless the test fails already.
#[track_caller]
pub fn assert_held(ran_out: &AtomicBool) {
    assert!(
        thread::panicking() || !ran_out.load(Ordering::SeqCst),
        "a call waited for the worker until its hold ran out"
    );
}

/// While it lives, the program gives up no wait for a lock of the folder, as it does after a few seconds else: a call that
/// waits for one under a [`Gate`] then waits until the gate runs out.
pub struct Patient(PathBuf);

impl Patient {
    pub fn with(folder: &Path) -> Patient {
        c600_shell_host::watch_patience(folder, true);
        Patient(folder.to_owned())
    }
}

impl Drop for Patient {
    fn drop(&mut self) {
        c600_shell_host::watch_patience(&self.0, false);
    }
}

struct Mark(mpsc::Sender<()>);

impl Drop for Mark {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

thread_local! {
    static MARKS: RefCell<Vec<Mark>> = const { RefCell::new(Vec::new()) };
}

/// Tells the end of each thread that called [`ThreadEnds::mark`]'s closure, once for each call: what a worker hands on is
/// there by then, whether anybody looked at it or not.
pub struct ThreadEnds(mpsc::Sender<()>, mpsc::Receiver<()>);

impl ThreadEnds {
    pub fn new() -> ThreadEnds {
        let (tell, told) = mpsc::channel();
        ThreadEnds(tell, told)
    }

    pub fn mark(&self) -> impl Fn() + Send + Sync + 'static {
        let tell = self.0.clone();
        move || MARKS.with_borrow_mut(|marks| marks.push(Mark(tell.clone())))
    }

    #[track_caller]
    pub fn wait(&self, what: &str) {
        recv_before(&self.1, what);
    }
}

/// Waits until a process of the program at `path` runs, as Windows lists them; elsewhere it only waits a while. The file is
/// not opened: a handle that may write to it makes a start at that moment fail.
#[track_caller]
pub fn process_runs(path: &Path) {
    let name = path.file_name().and_then(|name| name.to_str()).expect("the program's name");
    if !cfg!(windows) {
        thread::sleep(Duration::from_millis(200));
        return;
    }
    let filter = format!("IMAGENAME eq {name}");
    wait_until(&format!("a process of {name}"), || {
        let list = std::process::Command::new("tasklist").args(["/NH", "/FO", "CSV", "/FI", &filter]).output();
        let list = String::from_utf8_lossy(&list.expect("the processes").stdout).into_owned();
        if list.contains(name) { Ok(()) } else { Err(list) }
    });
}

/// Form 2 ("it is cheap"): interleaves `rounds` turns of `cheap` (batched `cheap_batch` times to clear timer
/// resolution) and `costly`, compares their smallest timings, and requires `cheap * factor < costly`.
#[track_caller]
pub fn assert_cheaper_than(
    what: &str,
    rounds: usize,
    cheap_batch: u32,
    factor: u32,
    mut cheap: impl FnMut(),
    mut costly: impl FnMut(),
) {
    assert!(rounds > 0 && cheap_batch > 0 && factor > 0);
    let (mut min_cheap, mut min_costly) = (Duration::MAX, Duration::MAX);
    for _ in 0..rounds {
        let t0 = Instant::now();
        for _ in 0..cheap_batch {
            cheap();
        }
        min_cheap = min_cheap.min(t0.elapsed());
        let t1 = Instant::now();
        costly();
        min_costly = min_costly.min(t1.elapsed());
    }
    let per_cheap = min_cheap / cheap_batch;
    assert!(
        min_cheap.saturating_mul(factor) < min_costly.saturating_mul(cheap_batch),
        "{what}: min cheap {per_cheap:?} (batch {cheap_batch}: {min_cheap:?}) is not {factor}x cheaper than min costly {min_costly:?}"
    );
}

/// Form 3 ("it ends"): polls until `Ok(done)` or [`GUARD`] expires, naming `what` and the last `Err(state)` seen.
#[track_caller]
pub fn wait_until<T, S: fmt::Debug>(what: &str, mut poll: impl FnMut() -> Result<T, S>) -> T {
    let deadline = Instant::now() + GUARD;
    loop {
        match poll() {
            Ok(done) => return done,
            Err(state) => {
                assert!(Instant::now() < deadline, "waited {GUARD:?} for {what}; last state: {state:?}");
                thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

/// Form 3 ("it ends"): receives from a channel within [`GUARD`], never blocking forever with bare `recv()`.
#[track_caller]
pub fn recv_before<T>(rx: &mpsc::Receiver<T>, what: &str) -> T {
    rx.recv_timeout(GUARD).unwrap_or_else(|e| panic!("waited {GUARD:?} for {what}; last state: {e:?}"))
}
