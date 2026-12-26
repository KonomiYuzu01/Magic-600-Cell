//! The computation of a repair list, apart from the layer (K2 P7-06; draft).
//!
//! The whole list takes seconds on a real state. So the layer hands it out as a [`RepairListJob`], which owns everything
//! that the kernel reads, for a host's worker to run ([`CommandLayer::take_repair_job`]), and takes the result in
//! ([`CommandLayer::finish_repair_job`]), as it does with the preview of a long word ([`super::computing`]).
//! [`CommandLayer::run_jobs`] makes the same job and runs it where it stands, so there is one computation.
//!
//! - A job that was handed out keeps its receipt, which runs, until its result, a stop, a moved state or a restart. The
//!   layer's half of it owns the stop flag, which the kernel asks inside every pair.
//! - One list is computed at a time. An ask of the solver's at the cap of the running one has the same job, so both
//!   commands get its end; an ask at another cap takes its place (`cancelled(superseded)`).
//! - A running list holds the exclusive lane against runs alone, as a preview that is computed does.
//! - Only the kernel's own end of the whole list reads as a list. An answer without rows, for a blocked or a closed cap,
//!   leaves the complete list of the same state that came before it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use c600_jumble::observe::cuts::{RepairSearch, RepairStatus};
use c600_jumble::state::{Cancel, State};

use super::computing::{pin, Stop};
use super::*;

/// How many pairs the kernel has looked at, and how many there are; 0 while it has not counted them.
#[derive(Default)]
struct Pairs {
    done: AtomicU64,
    total: AtomicU64,
}

/// The layer's half of a list that is computed elsewhere.
pub(super) struct Listing {
    stop: Stop,
    pairs: Arc<Pairs>,
    cap: i64,
    basis: Basis,
    /// The commands that asked for this list while it ran.
    pub(super) joined: Vec<Key>,
}

/// The state that a list is read at, as the layer checks it again when the result comes.
#[derive(PartialEq, Eq)]
struct Basis {
    session: String,
    epoch: u64,
    state: u64,
    digest: String,
    /// The set and the order of the menu, whose numbers the rows are.
    menu: Option<(String, String)>,
}

/// The computation of one repair list: it reads nothing but itself.
pub struct RepairListJob {
    stopped: Arc<AtomicBool>,
    pairs: Arc<Pairs>,
    id: u64,
    cap: i64,
    chunk: usize,
    context: Arc<Context>,
    state: State,
}

/// What a computation gave, for [`CommandLayer::finish_repair_job`].
pub struct BuiltRepairList {
    stopped: Arc<AtomicBool>,
    id: u64,
    made: Made,
}

enum Made {
    /// The kernel's whole answer, worded, and its digest.
    Answer(Value, String),
    Failed(Error),
}

impl Listing {
    pub(super) fn progress(&self) -> Option<(u64, u64)> {
        let total = self.pairs.total.load(Ordering::Relaxed);
        (total > 0).then(|| (self.pairs.done.load(Ordering::Relaxed), total))
    }
}

impl RepairListJob {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The cap that the solver named.
    pub fn cap(&self) -> i64 {
        self.cap
    }

    /// The answer for a computation that never came back, because its thread ended or could not start: the job fails with
    /// `KN5:resource_limit.engine_lost`, and nothing else does.
    pub fn lost(&self, detail: &str) -> BuiltRepairList {
        let made = Made::Failed(Error::new(code::ENGINE_LOST, detail));
        BuiltRepairList { stopped: Arc::clone(&self.stopped), id: self.id, made }
    }

    /// Computes the list. One that the layer let go of stops inside its pair.
    pub fn run(self) -> BuiltRepairList {
        self.run_with(&mut |_, _| {})
    }

    /// [`RepairListJob::run`], which calls `step` before the first pair and after every one, with the number of the pairs
    /// looked at and of all of them.
    #[doc(hidden)]
    pub fn run_with(self, step: &mut dyn FnMut(u64, u64)) -> BuiltRepairList {
        let given_up = self.lost("the repair list was given up");
        let made = match self.search(step) {
            Ok((RepairStatus::Complete | RepairStatus::Failed, answer)) => {
                let answer = repair::worded(answer, self.cap);
                let digest = digest(&answer);
                Made::Answer(answer, digest)
            }
            // Nothing but the layer's stop ends a search that has no budget.
            Ok(_) => return given_up,
            Err(error) => Made::Failed(Error::new(code::STATE_HASH_MISMATCH, format!("the jumbling engine: {error}"))),
        };
        BuiltRepairList { made, ..given_up }
    }

    fn search(&self, step: &mut dyn FnMut(u64, u64)) -> Result<(RepairStatus, Value), String> {
        let stopped = || self.stopped.load(Ordering::Relaxed);
        let cancel = Cancel(Some(&stopped));
        let mut tell = |done, total| {
            self.pairs.done.store(done, Ordering::Relaxed);
            self.pairs.total.store(total, Ordering::Relaxed);
            step(done, total);
        };
        let mut search = RepairSearch::new(&self.context, &self.state, self.cap, None, None, cancel)?;
        if search.status() == RepairStatus::Running {
            tell(0, search.total_pairs());
        }
        while search.status() == RepairStatus::Running {
            search.next_chunk(&self.context, self.chunk, cancel, &mut tell)?;
        }
        Ok((search.status(), search.finish()))
    }
}

impl BuiltRepairList {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Whether the layer has let go of the job, so that nothing needs the result any more.
    pub fn abandoned(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

impl<S: Store> CommandLayer<S> {
    /// Hands out the queued repair list, for the host to run it on a worker and to report it with
    /// [`CommandLayer::finish_repair_job`].
    pub fn take_repair_job(&mut self) -> Option<RepairListJob> {
        let at = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Repair { .. }))?;
        let JobKind::Repair { cap, chunk } = self.jobs[at].kind else { unreachable!("the position names a list") };
        self.generation += 1;
        let job = match self.repair_job(self.jobs[at].id, cap, chunk) {
            Ok(job) => job,
            Err(error) => {
                let job = self.jobs.remove(at)?;
                self.settle_job(&job, Status::Failed(error));
                self.reconcile_children();
                return None;
            }
        };
        let (stop, pairs) = (Stop(Arc::clone(&job.stopped)), Arc::clone(&job.pairs));
        let listing = Listing { stop, pairs, cap, basis: self.list_basis(), joined: Vec::new() };
        self.jobs[at].kind = JobKind::Listing(Box::new(listing));
        Some(job)
    }

    /// Takes in what a worker computed and settles the receipts of the commands that asked for it; the first one's is the
    /// answer. The result of a job that ended meanwhile, or of another session's, changes nothing (`None`).
    pub fn finish_repair_job(&mut self, built: BuiltRepairList) -> Option<Receipt> {
        let of = |job: &Job| matches!(&job.kind, JobKind::Listing(list) if Arc::ptr_eq(&list.stop.0, &built.stopped));
        let at = self.jobs.iter().position(of)?;
        let key = (self.jobs[at].scope.clone(), self.jobs[at].command.clone());
        // Whatever changes the state ends the list at once; a result of another one is never taken in all the same.
        self.end_outdated();
        // The place is looked up again: an outdated preview that stood before the list has gone.
        if let Some(at) = self.jobs.iter().position(of) {
            let job = self.jobs.remove(at)?;
            self.land_list(&job, built.made);
        }
        // A playback's step may be the list that just settled (EV4.20).
        self.reconcile_children();
        self.receipts.get(&key).map(|record| record.receipt.clone())
    }

    /// Runs queued list `job` where it stands.
    pub(super) fn build_list(&mut self, job: &Job, cap: i64, chunk: usize) {
        let made = self.repair_job(job.id, cap, chunk).map_or_else(Made::Failed, |list| list.run().made);
        self.land_list(job, made);
    }

    /// Everything that the list at `cap` is computed from, as it stands now.
    fn repair_job(&self, id: u64, cap: i64, chunk: usize) -> Result<RepairListJob, Error> {
        let (Some(twists), Some(jumbled)) = (&self.twists, &self.jumbled) else {
            let detail = format!("`{REPAIR_LIST_ROW}` reads the poses: Jumble is off");
            return Err(Error::new(MENU_WORD_NEEDS_JUMBLE_ON, detail));
        };
        let (context, state) = (Arc::clone(&twists.context), jumbled.derived.state().clone());
        Ok(RepairListJob { stopped: Arc::default(), pairs: Arc::default(), id, cap, chunk, context, state })
    }

    /// Settles list `job`: `completed(query)` with the digest of the kernel's answer, which is kept, or failed. The kernel's
    /// answer for a blocked or a closed cap is a fact about the configuration (BND.4) and no failure; it is kept beside the
    /// complete list that came before it.
    fn land_list(&mut self, job: &Job, made: Made) {
        let status = match made {
            Made::Answer(answer, digest) => {
                let complete = repair::complete(&answer);
                self.repairs.retain(|(_, kept)| !complete && repair::complete(kept));
                self.repairs.push((job.id, answer));
                let result = Some(ResultRef { job: Some(job.id), digest });
                let revision = self.revision.clone();
                Status::Completed(Completion { kind: CompletionKind::Query, revision, result })
            }
            Made::Failed(error) => Status::Failed(error),
        };
        self.settle_job(job, status);
        self.generation += 1;
    }

    /// The job of the list that a worker computes at `cap`, which answers command `key` too from now on.
    pub(super) fn join_list(&mut self, cap: i64, key: &Key) -> Option<u64> {
        self.jobs.iter_mut().find_map(|job| match &mut job.kind {
            JobKind::Listing(list) if list.cap == cap => {
                list.joined.push(key.clone());
                Some(job.id)
            }
            _ => None,
        })
    }

    /// Ends the list that a worker computes, if there is one: an ask at another cap took its place, or the state changed.
    pub(super) fn end_list(&mut self, reason: CancelReason) {
        let Some(at) = self.jobs.iter().position(|job| matches!(job.kind, JobKind::Listing(_))) else { return };
        let job = self.jobs.remove(at).expect("the position is in range");
        self.settle_job(&job, Status::Cancelled(reason));
        self.generation += 1;
    }

    /// Whether `list` was read at the state of now.
    pub(super) fn list_current(&self, list: &Listing) -> bool {
        list.basis == self.list_basis()
    }

    fn list_basis(&self) -> Basis {
        Basis {
            session: self.revision.session.clone(),
            epoch: self.revision.epoch,
            state: self.revision.state,
            digest: self.state_digest().to_owned(),
            menu: self.twists.as_ref().map(pin),
        }
    }
}
