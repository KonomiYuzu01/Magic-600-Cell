//! The command layer's side of the document rows and the log rows (LP4-14; ADR-D01.79 to .84; draft). The data and the
//! host's service are in [`crate::documents`].
//!
//! - Without the host's document service every row here, `app.exit` included, is `KN5:input.row_not_built`, as it was
//!   before LP4-14, or the host's own reason ([`CommandLayer::refuse_documents`]; K2 P3), and writes nothing.
//! - `file.document.new`, `.open`, `.save`, `.save_as` and `.close` and `app.exit` are answered at once from the
//!   service: a transient `completed(app)` or `completed(file)` whose result digests the service's answer
//!   ([`CommandLayer::document_result`]). They take no action number and change no live state.
//! - `file.document.compile`, `file.log.check` and `file.log.export` queue a job on the exclusive lane, which
//!   [`CommandLayer::run_jobs`] runs through the service. A commit does not cancel it: it reads documents and files,
//!   not the state the commit replaced (LI.25's file jobs finish). With a second handle of the service
//!   ([`CommandLayer::set_document_worker`]) the job runs on a thread of its own and each `run_jobs` looks after it; until
//!   it ends it is a live job, which `job.stop` ends (K2 P3). It may take as long as it needs; only a job that waits for
//!   the thread of an earlier one has a limit ([`crate::documents::TURN_LIMIT`]). An export takes its destination when its
//!   row is admitted, so the row is refused at once when another operation or a document has the file, and gives it back
//!   before its outcome is told or when it is cancelled ([`Documents::reserve`]).
//! - `file.log.import` is the explicit commit (ADR-D01.82): its confirm gate and its file check come before the token
//!   is spent, then the commit steps run as `twist.apply`'s do. Before the commit the recovery checkpoint is written
//!   and every playback state is stopped; the commit is one retained move whose word is the legal witness from the
//!   head back to the session's start and along the log's line.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c600_kernel::json::Value;
use c600_kernel::Derivation;

use super::{kernel_error, refused, steps_json, Caller, CommandLayer, Invocation, Job, JobKind, Key, Meta};
use crate::documents::{
    CheckedFile, DocumentKind, Documents, JobEnd, LogFormat, Reserved, DOCUMENT_CLOSE_ROW, DOCUMENT_COMPILE_ROW,
    DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW, DOCUMENT_SAVE_ROW, EXIT_ROW, LOG_CHECK_ROW,
    LOG_EXPORT_ROW, LOG_IMPORT_ROW,
};
use crate::forms;
use crate::receipt::{code, digest, CancelReason, Completion, CompletionKind, Error, ResultRef, Status};
use crate::store::Store;
use crate::table::{Lane, Row};

/// No proved path joins the session's head and the log's saved state (chapter 13: a target branch lacks a proved
/// journal navigation path): the log does not start at this session's start, or the line from the head back to the start
/// crosses a node that holds no retained word.
const BRANCH_PATH_UNPROVED: &str = "KN4:input.branch_path_unproved";

/// The layer's document state: the host's service, the answers its rows gave and the last import's checkpoint.
#[derive(Default)]
pub(super) struct Docs {
    service: Option<Box<dyn Documents>>,
    /// Why there is no service, when the host says so.
    absent: Option<Error>,
    worker: Option<Worker>,
    /// The job that an end left at work, until its answer settles its receipt. One worker has one at most.
    late: Option<(Key, Late)>,
    /// The job the worker still runs, while [`CommandLayer::run_jobs`] goes through the queue.
    held: Option<Job>,
    /// Each answer by the digest its receipt's result names (draft): transient, as a comparison is.
    results: BTreeMap<String, Value>,
    /// The recovery checkpoint the last import wrote before it committed (ADR-D01.82).
    checkpoint: Option<String>,
}

type Answer = (CompletionKind, Result<Value, Error>);

struct Late {
    id: u64,
    kind: CompletionKind,
    revision: crate::receipt::Revision,
    publication: crate::documents::Publication,
}

impl Late {
    fn status(&self) -> Option<Status> {
        Some(match self.publication.get()? {
            Err(error) => Status::Failed(error.clone()),
            Ok(answer) => Status::Completed(Completion {
                kind: self.kind.clone(),
                revision: self.revision.clone(),
                result: Some(ResultRef { job: Some(self.id), digest: digest(answer) }),
            }),
        })
    }
}

/// The host's second handle of its service and the job that runs on it, one at a time.
struct Worker {
    service: Arc<Mutex<Box<dyn Documents>>>,
    /// Who ends the run, and its answer once the handle told it ([`CommandLayer::set_document_worker`]).
    end: Arc<JobEnd>,
    run: Option<Run>,
    /// The job that waits for the thread of another one, and since when ([`Worker::waits`]).
    waiting: Option<(u64, Instant)>,
}

struct Run {
    job: u64,
    thread: JoinHandle<()>,
    /// The job's answer: what the handle told, or else what [`Ending`] tells when the thread ends.
    publication: crate::documents::Publication,
    /// What the job's admission took: the thread's, unless the job is cancelled first.
    reserved: Reserved,
    /// Whether an end waited for it already ([`Worker::wait`]).
    awaited: bool,
}

/// The end of a run's thread, however it ends, a service that breaks included: the file that the job still has is free first,
/// and then its answer is told, unless the handle told it before.
struct Ending {
    reserved: Reserved,
    publication: crate::documents::Publication,
    answer: Option<Result<Value, Error>>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        drop(self.reserved.take());
        let lost = || Err(Error::new(code::ENGINE_LOST, "the document job's thread ended"));
        let _ = self.publication.set(self.answer.take().unwrap_or_else(lost));
    }
}

/// How long the end of a session or an epoch waits for a document job's thread, once: about one poll of a host, whose
/// frame it holds.
const PATIENCE: Duration = Duration::from_millis(16);

impl Worker {
    /// The run, if it is job `id`'s own: the one place that tells a job that works from one that waits for the thread of
    /// another. The first has no limit, whoever asks: it goes on until it tells its answer or is cancelled, and when its
    /// session ends its outcome is unknown until then. The second waits [`Worker::waits`].
    fn own(&self, id: u64) -> Option<&Run> {
        self.run.as_ref().filter(|run| run.job == id)
    }

    /// How long job `id` waits for the thread of another job by now, from the first call for it on.
    fn waits(&mut self, id: u64) -> Duration {
        let since = self.waiting.filter(|(job, _)| *job == id).map_or_else(Instant::now, |(_, since)| since);
        self.waiting = Some((id, since));
        since.elapsed()
    }

    /// The answer of job `id` once its handle told it or its thread has ended. A first call starts the thread, after an
    /// earlier run that is still under way, of a stopped job or of one that told its answer, has ended. Where no thread
    /// starts, the job fails.
    fn answer(&mut self, id: u64, row: &str, args: &Value, reserved: &Reserved) -> Option<Answer> {
        if let Some(run) = self.own(id) {
            return run.publication.get().map(|answer| (kind(row), answer.clone()));
        }
        drop(self.run.take_if(|run| run.thread.is_finished()));
        if self.run.is_some() {
            if self.waits(id) < crate::documents::TURN_LIMIT {
                return None;
            }
            drop(reserved.take());
            return Some((kind(row), Err(Error::new(code::LANE_FULL, "the document worker is still busy"))));
        }
        let publication = self.end.begin();
        let ending = Ending { reserved: reserved.clone(), publication: publication.clone(), answer: None };
        let (service, name, given) = (self.service.clone(), row.to_owned(), args.clone());
        let work = move || {
            let mut ending = ending;
            let mut service = service.lock().unwrap_or_else(PoisonError::into_inner);
            ending.answer = Some(answer(service.as_mut(), &name, &given, &ending.reserved).1);
        };
        match std::thread::Builder::new().name("document-job".to_owned()).spawn(work) {
            Ok(thread) => {
                self.run = Some(Run { job: id, thread, publication, reserved: reserved.clone(), awaited: false });
                None
            }
            Err(_) => Some((kind(row), Err(Error::new(code::ENGINE_LOST, "the document worker could not start")))),
        }
    }

    /// Cancels the run, if its handle has not begun to write or keep what it made, and answers whether it did. The file
    /// that the job had is free then, though its thread still works: it writes nothing any more.
    fn cancel(&self) -> bool {
        let first = self.end.decide();
        if let Some(run) = self.run.as_ref().filter(|_| first) {
            drop(run.reserved.take());
        }
        first
    }

    /// Cancels the run unless `live` holds for its job.
    fn keep(&self, live: impl Fn(u64) -> bool) {
        if self.run.as_ref().is_some_and(|run| !live(run.job)) {
            self.cancel();
        }
    }

    /// Whether job `id` can still be stopped, and stops its run if so; it cannot once the handle began to write or keep
    /// what it made.
    fn stop(&self, id: u64) -> bool {
        self.own(id).is_none() || self.cancel()
    }

    /// Waits for the run's answer or its thread's end, [`PATIENCE`] at most and once only.
    fn wait(&mut self) {
        let Some(run) = self.run.as_mut().filter(|run| !run.awaited) else { return };
        run.awaited = true;
        let end = Instant::now() + PATIENCE;
        while !run.thread.is_finished() && run.publication.get().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Worker {
    /// Cancels the run and leaves a thread that takes longer than [`PATIENCE`] to itself: it ends at its next look at
    /// the documents or at `end`, or once the write that it had begun is done.
    fn drop(&mut self) {
        self.keep(|_| false);
        self.wait();
    }
}

/// What a document job of `row` completes.
fn kind(row: &str) -> CompletionKind {
    match row {
        DOCUMENT_COMPILE_ROW | LOG_CHECK_ROW => CompletionKind::Query,
        _ => CompletionKind::File,
    }
}

/// What `service` answers a document job, whose admission took `reserved`.
fn answer(service: &mut dyn Documents, row: &str, args: &Value, reserved: &Reserved) -> Answer {
    let field = |name: &str| args.get(name).and_then(Value::as_str).unwrap_or_default();
    let answer = match row {
        DOCUMENT_COMPILE_ROW => service.compile(field("document")),
        LOG_CHECK_ROW => service.check(field("file")),
        _ => service.export_reserved(reserved),
    };
    (kind(row), answer)
}

fn text<'a>(args: &'a BTreeMap<String, Value>, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Whether `row` runs as a job on the exclusive lane.
pub(super) fn document_job(row: &str) -> bool {
    matches!(row, DOCUMENT_COMPILE_ROW | LOG_CHECK_ROW | LOG_EXPORT_ROW)
}

impl<S: Store> CommandLayer<S> {
    // ----- the host's interface -----

    /// Installs the host's document service (ADR-D01.79 to .84; LP4-14). Without one, the document rows, the log rows
    /// and `app.exit` are refused with `KN5:input.row_not_built`, or as [`CommandLayer::refuse_documents`] says.
    pub fn set_documents(&mut self, documents: Box<dyn Documents>) {
        self.docs.service = Some(documents);
        self.docs.absent = None;
        self.generation += 1;
    }

    /// Runs the document jobs on a thread of their own, through `worker`, another handle of the service that
    /// [`CommandLayer::set_documents`] took (K2 P3). Whoever asks `end` first decides how the job ends
    /// ([`JobEnd::decide`]), so that it is stopped or it writes, never both: the layer when the job is stopped, and
    /// `worker` before it writes a file or keeps a check. A `worker` that comes second does neither, so what an earlier
    /// job left stands; a stop that comes second is too late, and the job completes. It completes as soon as `worker`
    /// tells its answer, which is when its file has its name and is free, or else when its thread ends; the next job waits
    /// for the thread either way. A layer has one worker in its life.
    pub fn set_document_worker(&mut self, worker: Box<dyn Documents>, end: Arc<JobEnd>) {
        assert!(self.docs.worker.is_none(), "a layer has one document worker");
        self.docs.worker = Some(Worker { service: Arc::new(Mutex::new(worker)), end, run: None, waiting: None });
    }

    /// Ends the document jobs, because their session or epoch ends (K2 P3). The worker's own decision is the only one:
    /// a job that has not begun to write or keep what it made is cancelled at once, one that has is answered as it told or
    /// ended, and one that is still at it after a wait of [`PATIENCE`], however long it wrote before, has an unknown outcome.
    /// Its receipt stays through every restart until its answer settles it.
    pub fn end_document_jobs(&mut self) {
        self.reconcile_documents();
        let (documents, others) =
            std::mem::take(&mut self.jobs).into_iter().partition(|job| matches!(job.kind, JobKind::Document { .. }));
        self.jobs = others;
        for Job { id, scope, command, kind, .. } in documents {
            let JobKind::Document { row, args, reserved } = kind else { continue };
            let key = (scope, command);
            if self.stop_document_job(id) {
                self.settle(&key, Status::Cancelled(CancelReason::ByUser));
                continue;
            }
            if let Some(worker) = &mut self.docs.worker {
                worker.wait();
            }
            self.run_document_job(id, &key, &row, &args, &reserved);
            if self.docs.held.take().is_some() {
                let run = self.docs.worker.as_ref().and_then(|worker| worker.own(id)).expect("a running job");
                let late = Late {
                    id,
                    kind: self::kind(&row),
                    revision: self.revision.clone(),
                    publication: run.publication.clone(),
                };
                // This run began after the thread of any earlier one had ended, and that one's answer is settled by now.
                assert!(self.docs.late.is_none(), "one worker has one late answer");
                self.docs.late = Some((key.clone(), late));
                self.settle(&key, Status::UnknownOutcome);
            }
        }
        self.generation += 1;
    }

    /// Whether job `id` can still be stopped: every job but a document job that already writes.
    pub(super) fn stop_document_job(&self, id: u64) -> bool {
        self.docs.worker.as_ref().is_none_or(|worker| worker.stop(id))
    }

    /// Records why the host has no document service: the rows that need it are refused with `reason` (K2 P3).
    pub fn refuse_documents(&mut self, reason: Error) {
        self.docs.absent = Some(reason);
        self.generation += 1;
    }

    fn documents_needed(&self, row: &str) -> Result<(), Error> {
        match (&self.docs.service, &self.docs.absent) {
            (Some(_), _) => Ok(()),
            (None, Some(reason)) => Err(reason.clone()),
            (None, None) => Err(Error::new(code::ROW_NOT_BUILT, format!("`{row}` needs the host's document service"))),
        }
    }

    /// The service's answer that a document or log row's result digest names, while this layer runs (draft).
    pub fn document_result(&self, hash: &str) -> Option<&Value> {
        self.docs.results.get(hash).or_else(|| {
            let (_, late) = self.docs.late.as_ref()?;
            late.publication.get()?.as_ref().ok().filter(|value| digest(value) == hash)
        })
    }

    /// The document job whose late answer is still awaited, or came and is not settled yet.
    pub(super) fn awaited_document(&self) -> Option<&Key> {
        self.docs.late.as_ref().map(|(key, _)| key)
    }

    pub(super) fn late_document(&self, key: &Key) -> Option<Status> {
        self.docs.late.as_ref().filter(|(awaited, _)| awaited == key)?.1.status()
    }

    /// Settles the late answer once it is there. From then on its receipt is like any other.
    pub(super) fn reconcile_documents(&mut self) {
        let Some((key, late)) = self.docs.late.take_if(|(_, late)| late.publication.get().is_some()) else { return };
        if let Some(Ok(answer)) = late.publication.get() {
            self.docs.results.insert(digest(answer), answer.clone());
        }
        self.settle(&key, late.status().expect("its answer is there"));
        self.generation += 1;
    }

    /// The recovery checkpoint the last `file.log.import` wrote before it committed (ADR-D01.82), while this layer runs.
    pub fn import_checkpoint(&self) -> Option<&str> {
        self.docs.checkpoint.as_deref()
    }

    // ----- availability and admission -----

    /// The argument-independent gates of a document or log row: the host's service, the exclusive lane for a job, and
    /// for the import the commit lane and Jumble off.
    pub(super) fn document_gates(&self, row: &Row) -> Result<(), Error> {
        self.documents_needed(&row.id)?;
        if document_job(&row.id) {
            return self.exclusive_free();
        }
        if row.id == LOG_IMPORT_ROW {
            if self.commit_held {
                return Err(Error::new(code::COMMIT_IN_FLIGHT, "another commit is in flight"));
            }
            return self.retained_mode();
        }
        Ok(())
    }

    /// Admits a document or log row. Refused, writing nothing, in this order: no service (`KN5:input.row_not_built`),
    /// an argument of another form (`KN5:input.argument_form`), a held exclusive lane for a job (`KN7:busy.lane_full`),
    /// and the service's own refusal, which for an export is that its destination is not to be had.
    pub(super) fn document_row(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        self.documents_needed(&row.id)?;
        forms::check_forms(row, args)?;
        if row.id == LOG_IMPORT_ROW {
            return self.import(caller, invocation, request);
        }
        if document_job(&row.id) {
            self.exclusive_free()?;
            let service = self.docs.service.as_mut().expect("checked above");
            let reserved = if row.id == LOG_EXPORT_ROW {
                let format = LogFormat::named(text(args, "format"))
                    .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`format` is a LogFormat"))?;
                service.reserve(format, text(args, "destination"))?
            } else {
                Reserved::default()
            };
            let id = self.next_job();
            if let Some(worker) = &mut self.docs.worker {
                // Its wait for an earlier thread, if there is one, begins now.
                worker.waits(id);
            }
            let kind = JobKind::Document { row: row.id.clone(), args: invocation.args.clone(), reserved };
            let (command, scope) = (invocation.command.clone(), caller.scope());
            self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
            self.generation += 1;
            return Ok((Some(id), Status::Running(id)));
        }
        let service = self.docs.service.as_mut().expect("checked above");
        let (kind, answer) = match row.id.as_str() {
            DOCUMENT_NEW_ROW => {
                let Some(kind) = DocumentKind::named(text(args, "kind")) else {
                    return refused(code::ARGUMENT_FORM, "`kind` is `log` or `script`");
                };
                (CompletionKind::App, service.create(kind)?)
            }
            DOCUMENT_OPEN_ROW => (CompletionKind::File, service.open(text(args, "file"))?),
            DOCUMENT_SAVE_ROW => (CompletionKind::File, service.save(text(args, "document"))?),
            DOCUMENT_SAVE_AS_ROW => {
                (CompletionKind::File, service.save_as(text(args, "document"), text(args, "destination"))?)
            }
            DOCUMENT_CLOSE_ROW => {
                let discard = args.get("discard") == Some(&Value::Bool(true));
                (CompletionKind::App, service.close(text(args, "document"), discard)?)
            }
            EXIT_ROW => (CompletionKind::App, service.exit()?),
            other => return refused(code::ROW_NOT_BUILT, format!("`{other}` is not a document row")),
        };
        Ok((None, self.document_answer(kind, None, answer)))
    }

    /// A completion whose result digests `answer`, which the layer keeps for [`CommandLayer::document_result`].
    fn document_answer(&mut self, kind: CompletionKind, job: Option<u64>, answer: Value) -> Status {
        let result = ResultRef { job, digest: digest(&answer) };
        self.docs.results.insert(result.digest.clone(), answer);
        Status::Completed(Completion { kind, revision: self.revision.clone(), result: Some(result) })
    }

    /// Runs a document job and settles its receipt: `completed(query)` for a compile or a check, `completed(file)` for
    /// an export, or `failed` with the service's error. A job that the worker still runs stays in the queue
    /// ([`CommandLayer::keep_document_job`]).
    pub(super) fn run_document_job(&mut self, id: u64, key: &Key, row: &str, args: &Value, reserved: &Reserved) {
        if let Err(error) = self.documents_needed(row) {
            self.settle(key, Status::Failed(error));
            return;
        }
        let answered = match (&mut self.docs.worker, &mut self.docs.service) {
            (Some(worker), _) => worker.answer(id, row, args, reserved),
            (None, service) => service.as_mut().map(|service| answer(service.as_mut(), row, args, reserved)),
        };
        let Some((kind, answer)) = answered else {
            let kind = JobKind::Document { row: row.to_owned(), args: args.clone(), reserved: reserved.clone() };
            let (scope, command) = key.clone();
            self.docs.held = Some(Job { id, command, scope, lane: Lane::Exclusive, kind });
            return;
        };
        let status = match answer {
            Ok(answer) => self.document_answer(kind, Some(id), answer),
            Err(error) => Status::Failed(error),
        };
        self.settle(key, status);
        self.generation += 1;
    }

    /// Puts the job the worker still runs back at the head of the queue, and cancels a run whose job is live no more:
    /// one that was stopped, or whose queue a reopen cleared.
    pub(super) fn keep_document_job(&mut self) {
        if let Some(job) = self.docs.held.take() {
            self.jobs.push_front(job);
        }
        if let Some(worker) = &self.docs.worker {
            worker.keep(|id| self.jobs.iter().any(|job| job.id == id));
        }
    }

    // ----- file.log.import -----

    /// `file.log.import {checked, token}` (ADR-D01.82; draft): makes a checked log the current session as one
    /// explicit commit.
    ///
    /// Before the token is spent: the solver's confirmation, `confirm: true` (`KN5:input.confirmation_required`), then
    /// the file check: the service's plan of a passed `file.log.check` of `checked`, the same checked file digest
    /// (refused with the service's code: no such check, a check that did not pass, or bytes that changed since). Then
    /// the commit steps run as `twist.apply`'s do: the token, the commit lane, its binding, Jumble off, the state and
    /// protection revisions, the head hash; the log's model identity (`KN1:input.identity_mismatch`); a proved path
    /// from the head to the log's state (`KN4:input.branch_path_unproved` when the log does not start at this session's
    /// start, or the line back to the start crosses a node that holds no retained word); and the kernel's derivation of
    /// that word under the protected set and the policy in force (`KN2:protection.orbit_would_move`), which must reach
    /// the log's saved state. A refusal changes nothing.
    ///
    /// Then, in this order: the recovery checkpoint of the live session ([`Documents::checkpoint`]); every playback
    /// state stopped with `KN7:cancelled.revision_replaced` and its action map emptied; the durable transaction. A write
    /// that fails answers `failed` and commits nothing; the checkpoint and the stopped states stay, which loses
    /// nothing. The transaction is FP.31's `retained_move` under this row, so the journal and the migration format do
    /// not change, `session.undo` returns to the state before the import, and a reopen replays it as any commit. The
    /// log's preferences are not applied: the layer holds none, and the service keeps the current ones.
    fn import(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let Some(checked) = invocation.args.get("checked").and_then(CheckedFile::from_json) else {
            return refused(code::ARGUMENT_FORM, "`checked` is a CheckedFileRef `{\"file\", \"sha256\"}`");
        };
        if invocation.args.get("confirm") != Some(&Value::Bool(true)) {
            return refused(code::CONFIRMATION_REQUIRED, "an import needs the solver's confirmation (ADR-D01.82)");
        }
        let service = self.docs.service.as_mut().expect("checked at admission");
        let plan = service.import_plan(&checked)?;
        if plan.checked != checked {
            return refused(code::STATE_HASH_MISMATCH, "the service's plan is for another checked file");
        }
        let binding = self.authenticate(invocation)?;
        self.commit_lane()?;
        self.bound(&binding, invocation)?;
        self.retained_mode()?;
        if binding.revision != Some((self.revision.state, self.revision.protection)) {
            return refused(code::REVISION_CHANGED, "the token's state or protection revision changed");
        }
        if self.current.digest() != self.nodes[&self.head].digest {
            return refused(code::STATE_HASH_MISMATCH, "the head hash differs from the head's recorded state");
        }
        if plan.model != self.kernel.identity().model_id {
            return refused(c600_kernel::codes::IDENTITY_MISMATCH, "the log was written under another model");
        }
        if plan.start != self.nodes[&0].digest {
            return refused(BRANCH_PATH_UNPROVED, "the log does not start at this session's start state");
        }
        let mut steps = match self.head {
            0 => Vec::new(),
            _ => steps_json(&self.path(0).map_err(|e| Error::new(BRANCH_PATH_UNPROVED, e.detail))?, false),
        };
        match &plan.line {
            Value::Array(line) => steps.extend(line.iter().cloned()),
            _ => return refused(code::ARGUMENT_FORM, "the plan's line is a list of steps"),
        }
        let recipe = self.kernel.recipe(&Value::Array(steps))?;
        let derived = match self.derive(&self.current, &recipe, &self.protected).map_err(kernel_error)? {
            Derivation::Derived(derived) => derived,
            Derivation::Refused(refusal) => return Err(refusal.refusal.into()),
        };
        if derived.state.digest() != plan.state {
            return refused(code::STATE_HASH_MISMATCH, "the log's line does not reach its saved state");
        }
        let service = self.docs.service.as_mut().expect("checked at admission");
        let checkpoint = match service.checkpoint() {
            Ok(name) => name,
            Err(error) => return Ok((None, Status::Failed(error))),
        };
        self.docs.checkpoint = Some(checkpoint);
        if let Err(error) = self.stop_playbacks_for_import() {
            return Ok((None, Status::Failed(error)));
        }
        let meta = Meta::of(caller, invocation, request);
        let adoption = self.commit_adoption(meta, recipe, derived.state, derived.word, None);
        self.transact(adoption)
    }
}
