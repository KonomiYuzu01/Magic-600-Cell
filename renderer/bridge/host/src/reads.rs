//! The Jumble reads that take longer than a frame, off the shell's frame thread (K2 P7-06, draft): the repair list at the
//! cap that the solver named, the tables that every exact read of the jumbled puzzle shares, and the release check of the
//! cut slice that was let go ([`Checks`]).
//!
//! One worker thread beside the one of the long words ([`crate::computing`]) does the list and the tables in their order.
//! The frame thread takes in what is ready on every pump and frame ([`crate::turns::Turns::run_jobs`]) and never waits for
//! it. The layer owns the list's job (`CommandLayer::take_repair_job`): its admission, its receipts, its end and its place.
//! This module only carries jobs and results, and starts none.
//!
//! - The tables take more than a second to build, once for a loaded model. The worker starts on them as soon as Jumble is
//!   on, so that a read finds them there. A list that comes first waits for them on the worker.
//! - The layer's own half of a job stops the worker inside its pair, and the end of a session stops the tables' build. So a
//!   list at another cap waits for little, and so does the end of a session, which drops the layer first and then joins the
//!   thread.
//! - A list whose computation panics, or whose thread is lost, fails alone. Without a thread it is computed where it stands.
//! - The release check has a thread of its own, started by the first slice that is let go: a list runs for up to 45 seconds
//!   and a check for one at most, and the solver waits for the check with the slice in the air. Both read copies.

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use c600_command::{BuiltRepairList, CommandLayer, RepairListJob, Revision, Store};
use c600_jumble::observe::cuts::release_check_until;
use c600_jumble::observe::{table_builds, tables_until};
use c600_jumble::rotation;
use c600_jumble::state::{Cancel, Halt, State};
use c600_jumble::Context as Exact;
use c600_kernel::json::Value;
use c600_kernel::request::Binding;

use crate::computing::Worker;

/// Where the worker is, for a test that holds it there or counts what it does ([`crate::ShellHost::watch_reads`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStep {
    /// Before the shared tables are built.
    Tables,
    /// Before anything of list `.0` is read.
    List(u64),
    /// In list `.0`, after `.1` pairs.
    Pairs(u64, u64),
    /// Before list `.0` goes back.
    Done(u64),
    /// In a release check, at its look number `.0` at its stop flag; at look 0 it has read nothing yet.
    Check(u64),
    /// Before a release check that came to its end goes back.
    Checked,
    /// On the thread of the session, which ends: the workers were told to stop, and it waits for them next.
    Ends,
}

/// What a test does at each [`ReadStep`], on the worker's thread but for [`ReadStep::Ends`].
#[doc(hidden)]
pub type Watch = Arc<dyn Fn(ReadStep) + Send + Sync>;

/// A read holds the model itself, so that a worker that waits holds nothing.
enum Read {
    Tables(Arc<Exact>),
    List(RepairListJob),
}

type Job = (Read, Option<Watch>);

/// Computes the list of `job`.
fn list(job: RepairListJob, watch: Option<&Watch>) -> BuiltRepairList {
    let at = |step: ReadStep| watch.into_iter().for_each(|watch| watch(step));
    let (id, lost) = (job.id(), job.lost("the repair list's computation panicked"));
    let run = || {
        at(ReadStep::List(id));
        job.run_with(&mut |done, _| at(ReadStep::Pairs(id, done)))
    };
    let built = catch_unwind(AssertUnwindSafe(run)).unwrap_or(lost);
    // A test's own panic here loses the thread, as nothing of the host's can.
    at(ReadStep::Done(id));
    built
}

/// Builds the shared tables, unless `stopped` says that nothing needs them any more. A failure is the next read's to tell.
fn tables(exact: &Exact, stopped: &AtomicBool, watch: Option<&Watch>) {
    let build = || {
        watch.into_iter().for_each(|watch| watch(ReadStep::Tables));
        let _ = tables_until(exact, Cancel(Some(&|| stopped.load(Ordering::Relaxed))));
    };
    let _ = catch_unwind(AssertUnwindSafe(build));
}

/// What a release check is of: the head that the slice was let go over, its cap and its menu item. The head names its
/// session, its state and its protection; the workspace's number says nothing about a turn and is 0 here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LetGo {
    head: Revision,
    cap: u32,
    item: u64,
}

impl LetGo {
    fn new(head: &Revision, cap: u32, item: u64) -> LetGo {
        LetGo { head: Revision { workspace: 0, ..head.clone() }, cap, item }
    }
}

/// Stops a check when it is let go of.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Everything that a release check is computed from: it reads nothing but itself.
struct CheckJob {
    exact: Arc<Exact>,
    state: State,
    letter: Binding,
    item: u64,
    stopped: Arc<AtomicBool>,
    watch: Option<Watch>,
}

/// How a check ended: with its canonical text, or with the words of its failure.
type Checked = Result<String, String>;

impl CheckJob {
    /// The check, or `None` once it was stopped.
    fn run(self) -> Option<Checked> {
        let at = |step: ReadStep| self.watch.iter().for_each(|watch| watch(step));
        let looks = Cell::new(0);
        let stopped = || {
            at(ReadStep::Check(looks.replace(looks.get() + 1)));
            self.stopped.load(Ordering::Relaxed)
        };
        let read = || self.read(Cancel(Some(&stopped)));
        let ended = match catch_unwind(AssertUnwindSafe(read)) {
            Ok(Ok(check)) => Ok(check.canonical()),
            Ok(Err(Halt::Cancelled)) => return None,
            Ok(Err(Halt::Failed(error))) => Err(error),
            Err(_) => Err("the turn's check panicked".to_owned()),
        };
        // A test's own panic here loses the thread, as nothing of the host's can.
        at(ReadStep::Checked);
        Some(ended)
    }

    /// The kernel's release check, with the pieces that cross the cut (`blocked_by`) when its cap is blocked.
    fn read(&self, cancel: Cancel) -> Result<Value, Halt> {
        cancel.check()?;
        let (cap, exact) = (self.letter.cap, &*self.exact);
        let turn = rotation::resolve(exact, self.state.menu(), &self.letter)
            .map_err(|error| Halt::Failed(format!("the letter [{cap}, {}] does not resolve: {error:?}", self.item)))?;
        let letter = ([i64::from(cap), self.item as i64], turn.twist);
        let mut check = release_check_until(exact, &self.state, &letter, Some(i64::from(cap)), None, cancel)?;
        if check.get("failing_status").and_then(Value::as_str) == Some("blocked") {
            let crossing = self.state.clone().straddler_set_until(exact, cap as usize, None, cancel)?.pieces;
            if let Value::Object(fields) = &mut check {
                let pieces = crossing.into_iter().map(|piece| Value::Int(i64::from(piece))).collect();
                fields.insert("blocked_by".to_owned(), Value::Array(pieces));
            }
        }
        Ok(check)
    }
}

/// The check that was asked for last. Letting it go stops it.
struct Newest {
    of: LetGo,
    stop: Stop,
    ended: Option<Checked>,
}

/// The release checks of one session, on a thread of their own. Only the newest one counts: another turn that is let go
/// takes its place, and so does nothing at all once the head is another one. The check that lost its place stops at its
/// next look, so the next one waits for little, and what it still gives is nobody's.
#[derive(Default)]
struct Checks {
    /// It stands before the thread, which is joined: the session's end stops the check first.
    newest: Option<Newest>,
    worker: Option<Worker<CheckJob, (Arc<AtomicBool>, Option<Checked>)>>,
}

impl Checks {
    /// The check of `of` as far as it is known: its text, `None` while it is computed, or why there is none, which is told
    /// once. The first question starts it on `job`'s copy of the head.
    fn ask(&mut self, of: LetGo, job: impl FnOnce(Arc<AtomicBool>) -> CheckJob) -> Result<Option<String>, String> {
        self.land();
        if self.newest.as_ref().is_none_or(|newest| newest.of != of) {
            let stopped = Arc::new(AtomicBool::new(false));
            // The older check is told to stop here.
            self.newest = Some(Newest { of, stop: Stop(Arc::clone(&stopped)), ended: None });
            self.start(job(stopped));
        }
        let ended = self.newest.as_mut().and_then(|newest| newest.ended.clone()).transpose();
        if ended.is_err() {
            self.newest = None;
        }
        ended
    }

    /// Hands `job` to the thread. Without one the check fails: the frame thread computes none.
    fn start(&mut self, job: CheckJob) {
        if self.worker.is_none() {
            let work = |job: CheckJob| (Arc::clone(&job.stopped), job.run());
            self.worker = Worker::start("c600-shell-checks", work);
        }
        if self.worker.as_ref().is_none_or(|worker| worker.submit(job).is_err()) {
            self.lose();
        }
    }

    /// The thread is gone, and with it the check that it had. The next check starts another.
    fn lose(&mut self) {
        self.worker = None;
        if let Some(newest) = &mut self.newest {
            newest.ended.get_or_insert_with(|| Err("the thread that checked the turn ended".to_owned()));
        }
    }

    /// Takes in what the thread finished.
    fn land(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok((of, ended)) => {
                    if let Some(newest) = self.newest.as_mut().filter(|newest| Arc::ptr_eq(&newest.stop.0, &of)) {
                        newest.ended = ended;
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.lose(),
            }
        }
    }

    /// The session stands at `head` now: a check of another head stops.
    fn stands(&mut self, head: &Revision) {
        self.newest.take_if(|newest| newest.of != LetGo::new(head, newest.of.cap, newest.of.item));
    }
}

/// The Jumble reads of one session. It is dropped after the session's layer, whose end stops the list.
#[derive(Default)]
pub(crate) struct Reads {
    worker: Option<Worker<Job, Option<BuiltRepairList>>>,
    /// The answer of the newest list, should its thread be lost.
    lost: Option<BuiltRepairList>,
    /// Whether this session has asked for the shared tables.
    asked: bool,
    /// Set when the session ends, to stop the tables' build.
    ended: Arc<AtomicBool>,
    checks: Checks,
    watch: Option<Watch>,
}

impl Drop for Reads {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Relaxed);
        self.checks.newest = None;
        self.watch.iter().for_each(|watch| watch(ReadStep::Ends));
    }
}

impl Reads {
    /// Gives the layer what the worker finished, has the shared tables built once Jumble is on, and takes the queued list.
    pub(crate) fn turn<S: Store>(&mut self, layer: &mut CommandLayer<S>, exact: &Arc<Exact>) {
        self.checks.stands(layer.revision());
        while let Some(built) = self.next() {
            self.land(layer, built);
        }
        if !self.asked && layer.jumbled().is_some() {
            self.asked = true;
            if table_builds(exact) == 0 {
                // Without a thread they are left to the read that needs them.
                let _ = self.submit(Read::Tables(Arc::clone(exact)));
            }
        }
        if let Some(job) = layer.take_repair_job() {
            self.lost = Some(job.lost("the thread that computed the repair list ended"));
            if let Some(Read::List(job)) = self.submit(Read::List(job)) {
                self.land(layer, list(job, None));
            }
        }
    }

    fn land<S: Store>(&mut self, layer: &mut CommandLayer<S>, built: BuiltRepairList) {
        if layer.finish_repair_job(built).is_some() {
            self.lost = None;
        }
    }

    /// The next list that is ready. A thread that ended with a list answers for it, and the next read starts another.
    fn next(&mut self) -> Option<BuiltRepairList> {
        loop {
            match self.worker.as_ref()?.done.try_recv() {
                Ok(Some(built)) => return Some(built),
                Ok(None) => {} // the tables
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    return self.lost.take();
                }
            }
        }
    }

    /// Hands `read` to the worker, or gives it back when there is no thread.
    fn submit(&mut self, read: Read) -> Option<Read> {
        if self.worker.is_none() {
            let ended = Arc::clone(&self.ended);
            let work = move |(read, watch): Job| match read {
                Read::Tables(exact) => {
                    tables(&exact, &ended, watch.as_ref());
                    None
                }
                Read::List(job) => Some(list(job, watch.as_ref())),
            };
            self.worker = Worker::start("c600-shell-reads", work);
        }
        match &self.worker {
            Some(worker) => worker.submit((read, self.watch.clone())).err().map(|(read, _)| read),
            None => Some(read),
        }
    }

    /// The release check of `letter`, item `item` of its cap's menu, on `state` at `head`: its canonical text, `None` while it
    /// is computed, or why there is none. It returns at once; only a check that is not known yet copies the state.
    pub(crate) fn check(
        &mut self,
        exact: &Arc<Exact>,
        head: &Revision,
        state: &State,
        letter: Binding,
        item: u64,
    ) -> Result<Option<String>, String> {
        let (of, watch) = (LetGo::new(head, letter.cap, item), self.watch.clone());
        let job = |stopped| CheckJob { exact: Arc::clone(exact), state: state.clone(), letter, item, stopped, watch };
        self.checks.ask(of, job)
    }

    pub(crate) fn watch(&mut self, watch: Watch) {
        self.watch = Some(watch);
    }
}
