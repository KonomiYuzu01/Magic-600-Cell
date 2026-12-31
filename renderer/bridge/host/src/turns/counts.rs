//! The evaluations of filters (`filter.preview` and the applied filter, K2's package P5).
//!
//! The host evaluates them itself, one at a time, on a thread that needs nothing of the session, and never waits for one: a
//! filter goes over all 177,120 places. Counts come before the applied filter.
//!
//! - **A count.** The layer captured the whole request when it admitted the job. The report names that request by the
//!   handle that was taken before the thread started (`CommandLayer::finish_filter_preview`), not by the job's number, so
//!   a count that ends after its session, its epoch or its filter has gone changes nothing.
//! - **The applied filter.** Its membership is of one state. Here it is held with the request that it answers, and
//!   whoever reads it goes through [`Turns::filters_now`], which first asks the layer whether that request is still
//!   the present one. So a membership of an earlier state is dropped, and never shown.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread;

use c600_command::code::ENGINE_LOST;
use c600_command::filter::{
    AppliedFilterRequest, CheckedEvaluation, FilterEvaluator, ReportHandle, Selection, SyncFilterEvaluator,
    FILTER_PREVIEW_ROW,
};
use c600_command::Error;

use super::Turns;
use crate::filters::{self, Applied, FiltersNow, Listed};
use crate::readings::piece::Source;

/// The evaluation that runs, the applied filter as the display has it, and the model's tables, which the first
/// evaluation makes on its thread.
#[derive(Default)]
pub(super) struct Counts {
    pub(super) running: Option<Running>,
    tables: Arc<OnceLock<Result<SyncFilterEvaluator, Error>>>,
    applied: Applied,
    /// The layer's generation when no filter was found to evaluate.
    looked: Option<u64>,
    /// How often `applied` changed.
    changes: u64,
    listed: Option<Listed>,
    /// What [`Turns::filter_serial`] last told, and of what.
    told: Option<((u64, u64), u64)>,
    #[cfg(test)]
    pub(super) gate: Arc<std::sync::Mutex<()>>,
}

pub(super) enum Running {
    Count(ReportHandle, Receiver<Result<CheckedEvaluation, Error>>),
    Applied(AppliedFilterRequest, Receiver<Result<Selection, Error>>),
}

/// What an evaluation sent, once it has ended.
fn ended<T>(end: &Receiver<Result<T, Error>>) -> Option<Result<T, Error>> {
    match end.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => {
            Some(Err(Error::new(ENGINE_LOST, "the filter's evaluation ended without a result")))
        }
    }
}

impl Turns {
    /// The live jobs that the host ends itself: the counts of filters, here, and the other rows of [`filters`]. No one
    /// else is given them.
    pub(crate) fn typed_counts(&self) -> BTreeSet<u64> {
        let Some(layer) = self.layer.as_deref() else { return BTreeSet::new() };
        layer.live_jobs().into_iter().filter(|job| filters::serves(&job.row)).map(|job| job.id).collect()
    }

    /// Where the page of a piece reads: the session's journal, its models and the tables of the filters.
    pub(crate) fn piece_source(&self) -> Option<Source> {
        let journal = Arc::new(self.layer.as_deref()?.store().history_reader());
        let (kernel, exact, filters) = (self.kernel.clone(), self.exact.clone(), self.counts.tables.clone());
        Some(Source { journal, kernel, exact, filters })
    }

    /// Takes the evaluation that has ended, and starts the next one. It waits for none.
    pub(super) fn run_counts(&mut self) {
        match self.counts.running.take() {
            Some(Running::Count(handle, end)) => {
                let Some(result) = ended(&end) else {
                    self.counts.running = Some(Running::Count(handle, end));
                    return;
                };
                let counted = result.as_ref().ok().map(|one| (one.request_id().job(), one.counts().to_json()));
                let Some(layer) = self.layer.as_deref_mut() else { return };
                self.reported = counted;
                layer.finish_filter_preview(handle.report(result));
                self.reconcile(None);
            }
            Some(Running::Applied(request, end)) => {
                let Some(result) = ended(&end) else {
                    self.counts.running = Some(Running::Applied(request, end));
                    return;
                };
                // Only the evaluation that is waited for lands: the filter or the state may have changed meanwhile.
                if matches!(&self.counts.applied, Applied::Counting(waiting) if waiting.is(&request)) {
                    self.applied_is(match result {
                        Ok(selection) => Applied::Ready(request, selection),
                        Err(error) => Applied::Failed(request, error),
                    });
                }
            }
            None => {}
        }
        self.start_count();
        self.follow_applied();
        self.start_applied();
    }

    /// The filters of the session's present state. This evaluates nothing: what has to be evaluated for that state is
    /// `Counting` until its evaluation has ended ([`Turns::run_jobs`]). `None` once the session is closed.
    pub(crate) fn filters_now(&mut self) -> Option<FiltersNow<'_>> {
        self.follow_applied();
        Listed::follow(&mut self.counts.listed, self.layer.as_deref()?);
        let tables = self.counts.tables.get().and_then(|tables| tables.as_ref().ok());
        let (applied, listed) = (&self.counts.applied, self.counts.listed.as_ref()?);
        Some(FiltersNow { applied, listed, tables, session: self.session()? })
    }

    /// A number that is another one whenever something about the filters may have changed, in this session or a later one.
    pub(crate) fn filter_serial(&mut self) -> u64 {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        self.follow_applied();
        let of = (self.layer.as_deref().map_or(0, |layer| layer.generation()), self.counts.changes);
        match self.counts.told {
            Some((then, serial)) if then == of => serial,
            _ => {
                let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
                self.counts.told = Some((of, serial));
                serial
            }
        }
    }

    fn applied_is(&mut self, applied: Applied) {
        self.counts.applied = applied;
        self.counts.changes += 1;
    }

    /// Drops what is held of the applied filter when it is not of the present, and captures the present.
    fn follow_applied(&mut self) {
        let Some(layer) = self.layer.as_deref() else { return };
        let held = self.counts.applied.request();
        let stands = match held {
            Some(request) => layer.applied_filter_stands(request),
            None => self.counts.looked == Some(layer.generation()),
        };
        if stands {
            return;
        }
        let now = match layer.applied_filter_request(held) {
            Ok(None) => Applied::None,
            Ok(Some(request)) => Applied::Counting(request),
            Err(why) => Applied::Unavailable(why),
        };
        self.counts.looked = Some(layer.generation());
        let same = match (&self.counts.applied, &now) {
            (Applied::None, Applied::None) => true,
            (Applied::Unavailable(before), Applied::Unavailable(now)) => before == now,
            _ => false,
        };
        if !same {
            self.applied_is(now);
        }
    }

    /// Runs `work` with the model's tables on a thread of its own, and gives where its result comes.
    fn evaluate<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&SyncFilterEvaluator) -> Result<T, Error> + Send + 'static,
    ) -> Result<Receiver<Result<T, Error>>, Error> {
        let (outbox, end) = mpsc::channel();
        let (tables, kernel, exact) = (self.counts.tables.clone(), self.kernel.clone(), self.exact.clone());
        let past = self.programs.past();
        #[cfg(test)]
        let gate = self.counts.gate.clone();
        let run = move || {
            #[cfg(test)]
            drop(gate.lock());
            let tables = tables.get_or_init(|| SyncFilterEvaluator::new(kernel, exact));
            let _ = outbox.send(tables.as_ref().map_err(Error::clone).and_then(work));
            drop(past);
        };
        let thread = thread::Builder::new().name("c600 filter count".to_owned()).spawn(run);
        let thread =
            thread.map_err(|why| Error::new(ENGINE_LOST, format!("the filter's evaluation did not start: {why}")))?;
        self.programs.hold(thread);
        Ok(end)
    }

    fn start_count(&mut self) {
        let Some(layer) = self.layer.as_deref_mut() else { return };
        let Some(job) = layer.take_program_job_where(|job| job.row == FILTER_PREVIEW_ROW) else { return };
        let Some(request) = layer.filter_preview_request(job.job).cloned() else { return };
        let handle = request.handle();
        match self.evaluate(move |tables| tables.evaluate(&request)) {
            Ok(end) => self.counts.running = Some(Running::Count(handle, end)),
            Err(error) => {
                if let Some(layer) = self.layer.as_deref_mut() {
                    layer.finish_filter_preview(handle.failed(error));
                }
                self.reconcile(None);
            }
        }
    }

    fn start_applied(&mut self) {
        let Applied::Counting(request) = &self.counts.applied else { return };
        if self.counts.running.is_some() {
            return;
        }
        let (request, captured) = (request.clone(), request.clone());
        match self.evaluate(move |tables| tables.applied(&captured)) {
            Ok(end) => self.counts.running = Some(Running::Applied(request, end)),
            Err(error) => self.applied_is(Applied::Failed(request, error)),
        }
    }
}
