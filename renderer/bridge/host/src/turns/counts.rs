//! The counts of the filters that the solver typed (`filter.preview`, K2's package P5).
//!
//! The host counts them itself, one at a time, on a thread that needs nothing of the session: the layer captured the
//! whole request when it admitted the job. The report names that request by the handle that was taken before the thread
//! started (`CommandLayer::finish_filter_preview`), not by the job's number, so a count that ends after its session, its
//! epoch or its filter has gone changes nothing. The count of the standing layer is its pinned entry's, which
//! [`Turns::take_job`] hands out.

use std::collections::BTreeSet;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread;

use c600_command::code::ENGINE_LOST;
use c600_command::filter::{CheckedEvaluation, FilterEvaluator, ReportHandle, RequestOrigin, SyncFilterEvaluator};
use c600_command::Error;

use super::Turns;

/// The count that runs, and the model's tables, which the first count makes on its thread.
#[derive(Default)]
pub(super) struct Counts {
    running: Option<Counting>,
    tables: Arc<OnceLock<Result<SyncFilterEvaluator, Error>>>,
}

struct Counting {
    handle: ReportHandle,
    end: Receiver<Result<CheckedEvaluation, Error>>,
}

impl Turns {
    /// The live jobs that count a filter the solver typed. No one else is given them.
    pub(crate) fn typed_counts(&self) -> BTreeSet<u64> {
        let Some(layer) = self.layer.as_deref() else { return BTreeSet::new() };
        let typed = |job: &u64| {
            let request = layer.filter_preview_request(*job);
            request.is_some_and(|request| matches!(request.id().origin(), RequestOrigin::Editor(_)))
        };
        layer.live_jobs().into_iter().map(|job| job.id).filter(typed).collect()
    }

    /// Reports the count that has ended, and starts the next one. It waits for none.
    pub(super) fn run_counts(&mut self) {
        if let Some(Counting { handle, end }) = &self.counts.running {
            let result = match end.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    Err(Error::new(ENGINE_LOST, "the filter's count ended without a result"))
                }
            };
            let counted = result.as_ref().ok().map(|one| (one.request_id().job(), one.counts().to_json()));
            let report = handle.report(result);
            self.counts.running = None;
            let Some(layer) = self.layer.as_deref_mut() else { return };
            self.reported = counted;
            layer.finish_filter_preview(report);
            self.reconcile(None);
        }
        self.start_count();
    }

    fn start_count(&mut self) {
        let typed = self.typed_counts();
        let Some(layer) = self.layer.as_deref_mut().filter(|_| !typed.is_empty()) else { return };
        let Some(job) = layer.take_program_job_where(|job| typed.contains(&job.job)) else { return };
        let Some(request) = layer.filter_preview_request(job.job).cloned() else { return };
        let handle = request.handle();
        let (outbox, end) = mpsc::channel();
        let (tables, kernel, exact) = (self.counts.tables.clone(), self.kernel.clone(), self.exact.clone());
        let past = self.programs.past();
        let work = move || {
            let tables = tables.get_or_init(|| SyncFilterEvaluator::new(kernel, exact));
            let _ = outbox.send(tables.as_ref().map_err(Error::clone).and_then(|tables| tables.evaluate(&request)));
            drop(past);
        };
        match thread::Builder::new().name("c600 filter count".to_owned()).spawn(work) {
            Ok(thread) => {
                self.programs.hold(thread);
                self.counts.running = Some(Counting { handle, end });
            }
            Err(error) => {
                let error = Error::new(ENGINE_LOST, format!("the filter's count did not start: {error}"));
                layer.finish_filter_preview(handle.failed(error));
                self.reconcile(None);
            }
        }
    }
}
