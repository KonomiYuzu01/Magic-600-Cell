//! The Jumble reads that take longer than a frame, off the shell's frame thread (K2 P7-06, draft): the repair list at the
//! cap that the solver named, and the tables that every exact read of the jumbled puzzle shares.
//!
//! One worker thread beside the one of the long words ([`crate::computing`]) does them in their order. The frame thread
//! takes in what is ready on every pump and frame ([`crate::turns::Turns::run_jobs`]) and never waits for it. The layer
//! owns the list's job (`CommandLayer::take_repair_job`): its admission, its receipts, its end and its place. This module
//! only carries jobs and results, and starts none.
//!
//! - The tables take more than a second to build, once for a loaded model. The worker starts on them as soon as Jumble is
//!   on, so that a read finds them there. A list that comes first waits for them on the worker.
//! - The layer's own half of a job stops the worker inside its pair, and the end of a session stops the tables' build. So a
//!   list at another cap waits for little, and so does the end of a session, which drops the layer first and then joins the
//!   thread.
//! - A list whose computation panics, or whose thread is lost, fails alone. Without a thread it is computed where it stands.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use c600_command::{BuiltRepairList, CommandLayer, RepairListJob, Store};
use c600_jumble::observe::{table_builds, tables_until};
use c600_jumble::state::Cancel;
use c600_jumble::Context as Exact;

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
}

/// What a test does at each [`ReadStep`], on the worker's thread.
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
    watch: Option<Watch>,
}

impl Drop for Reads {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Relaxed);
    }
}

impl Reads {
    /// Gives the layer what the worker finished, has the shared tables built once Jumble is on, and takes the queued list.
    pub(crate) fn turn<S: Store>(&mut self, layer: &mut CommandLayer<S>, exact: &Arc<Exact>) {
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

    pub(crate) fn watch(&mut self, watch: Watch) {
        self.watch = Some(watch);
    }
}
