//! What the check of a Jumble lesson has to know of the state and what takes seconds to compute, at the covers of an open
//! cap of a deep state about four: one thread computes it, and the frame's thread never waits. The check says so until it
//! is there ([`super::m6h_lesson`]), and the window asks again.
//!
//! One question stands at a time, that of the newest check. Another level, another state or another opening takes its
//! place, and what was computed for it is nobody's.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use c600_jumble::observe::cuts::{counts_until, covers_until, rim_summary_until};
use c600_jumble::state::{Cancel, Halt, State};
use c600_jumble::Context as Exact;
use c600_kernel::json::Value;

use super::table::Deed;
use crate::computing::Worker;

/// What a question is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Of {
    pub opening: String,
    pub digest: String,
    pub deed: &'static Deed,
}

/// What a state says to the deed that asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// N_c and the floor of the cap; `None` when it cannot turn.
    Seams(Option<(i64, i64)>),
    /// How many pieces block the cap, and of each pair of caps whether the one covers the other; `None` where that is not
    /// defined.
    Blocked { pieces: usize, covers: [Option<bool>; 3] },
    /// N.
    Count(i64),
}

pub(crate) struct Job {
    of: &'static Deed,
    exact: Arc<Exact>,
    state: State,
    stopped: Arc<AtomicBool>,
}

type Done = (Arc<AtomicBool>, Result<Found, String>);

struct Asked {
    of: Of,
    stopped: Arc<AtomicBool>,
    found: Option<Result<Found, String>>,
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct Facts {
    /// It stands before the thread, which is joined at the end: so the thread is told to stop first.
    asked: Option<Asked>,
    worker: Option<Worker<Job, Done>>,
}

/// Whether `deed` asks for something that is computed here.
pub(crate) fn asks(deed: &Deed) -> bool {
    matches!(deed, Deed::Seams { .. } | Deed::BlockedCap { .. } | Deed::Repair)
}

impl Facts {
    /// What is known to the question `of`: `None` while it is computed, and why it could not be, which is told once. The
    /// first question starts it on a copy of the state.
    pub(crate) fn ask(&mut self, of: Of, at: impl FnOnce() -> (Arc<Exact>, State)) -> Result<Option<Found>, String> {
        self.land();
        if self.asked.as_ref().is_none_or(|asked| asked.of != of) {
            let (stopped, (exact, state)) = (Arc::new(AtomicBool::new(false)), at());
            let job = Job { of: of.deed, exact, state, stopped: Arc::clone(&stopped) };
            // The older question is told to stop here.
            self.asked = Some(Asked { of, stopped, found: None });
            if self.worker.is_none() {
                self.worker = Worker::start("c600-shell-lessons", run);
            }
            if self.worker.as_ref().is_none_or(|worker| worker.submit(job).is_err()) {
                self.lose();
            }
        }
        let found = self.asked.as_ref().and_then(|asked| asked.found.clone()).transpose();
        if found.is_err() {
            self.asked = None;
        }
        found
    }

    /// The thread is gone, and with it the question that it had. The next one starts another.
    fn lose(&mut self) {
        self.worker = None;
        if let Some(asked) = &mut self.asked {
            asked.found.get_or_insert_with(|| Err("the thread that read the state ended".to_owned()));
        }
    }

    fn land(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok((of, found)) => {
                    if let Some(asked) = self.asked.as_mut().filter(|asked| Arc::ptr_eq(&asked.stopped, &of)) {
                        asked.found = Some(found);
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.lose(),
            }
        }
    }
}

fn run(mut job: Job) -> Done {
    let stopped = Arc::clone(&job.stopped);
    let stop = || stopped.load(Ordering::Relaxed);
    let compute = || compute(job.of, &job.exact, &mut job.state, Cancel(Some(&stop)));
    let found = match catch_unwind(AssertUnwindSafe(compute)) {
        Ok(Ok(found)) => Ok(found),
        Ok(Err(Halt::Cancelled)) => Err("the question was taken back".to_owned()),
        Ok(Err(Halt::Failed(why))) => Err(why),
        Err(_) => Err("the reading of the state panicked".to_owned()),
    };
    (stopped, found)
}

fn compute(deed: &Deed, exact: &Exact, state: &mut State, cancel: Cancel) -> Result<Found, Halt> {
    match deed {
        Deed::Seams { cap } => {
            let rims = rim_summary_until(exact, state, Some(&[i64::from(*cap)]), None, cancel)?;
            let row = rims.get("rows").and_then(Value::as_array).and_then(|rows| rows.first());
            let number = |name: &str| row?.get(name)?.as_i64();
            Ok(Found::Seams(number("N_c").zip(number("F_c"))))
        }
        Deed::BlockedCap { cap, covers } => {
            let pieces = state.straddler_set_until(exact, *cap as usize, None, cancel)?.pieces.len();
            let mut read = [None; 3];
            for (read, cover) in read.iter_mut().zip(covers) {
                // Of a cap that is blocked or closed nothing is answered: no cap covers it, and that is no No.
                let answers = covers_until(exact, state, i64::from(cover.of), None, cancel)?;
                let rows = answers.get("answers").and_then(Value::as_array).into_iter().flatten();
                let mut rows = rows.filter(|row| row.get("cap").and_then(Value::as_i64) == Some(i64::from(cover.by)));
                let covers = rows.next().and_then(|row| row.get("d_covers_c")?.get("covers"));
                *read = covers.map(|covers| *covers == Value::Bool(true));
            }
            Ok(Found::Blocked { pieces, covers: read })
        }
        Deed::Repair => Ok(Found::Count(counts_until(exact, state, cancel)?.n)),
        _ => Err(Halt::Failed("the level asks for nothing of the state".to_owned())),
    }
}
