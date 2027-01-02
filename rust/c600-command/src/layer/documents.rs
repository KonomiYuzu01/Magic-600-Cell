//! The command layer's side of the document rows and the log rows (LP4-14; ADR-D01.79 to .84; draft). The data and the
//! host's service are in [`crate::documents`].
//!
//! - Without the host's document service every row here, `app.exit` included, is `KN5:input.row_not_built`, as it was
//!   before LP4-14, or the host's own reason ([`CommandLayer::refuse_documents`]; K2 P3), and writes nothing.
//! - `file.document.new`, `.open`, `.save`, `.save_as` and `.close` and `app.exit` are answered at once from the
//!   service: a transient `completed(app)` or `completed(file)` whose result digests the service's answer
//!   ([`CommandLayer::document_result`]). They take no action number and change no live state. Only where `.open` or
//!   `.save_as` puts a file into the box, that is an action of its own (`layer/shelves.rs`, `file.box.set` too).
//! - `file.document.compile`, `file.log.check`, `file.log.summary` and `file.log.export` queue a job on the exclusive
//!   lane, which [`CommandLayer::run_jobs`] runs through the service. A commit does not cancel it: it reads documents and
//!   files, not the state the commit replaced (LI.25's file jobs finish). With a second handle of the service
//!   ([`CommandLayer::set_document_worker`]) the job runs on a thread of its own and each `run_jobs` looks after it; until
//!   it ends it is a live job, which `job.stop` ends (K2 P3). It may take as long as it needs; only a job that waits for
//!   the thread of an earlier one has a limit ([`crate::documents::TURN_LIMIT`]). An export takes its destination when its
//!   row is admitted, so the row is refused at once when another operation or a document has the file, and gives it back
//!   before its outcome is told or when it is cancelled ([`Documents::reserve`]).
//! - `file.session.backup` (K2 P9) is such a job, on the worker alone, since nothing else could stop it. Its admission
//!   reads the solve's moment and lets the service pin its own and take the destination, all in one call, so no action
//!   comes between them. What it then holds is the moment of its admission, however the solver goes on. A stop and the
//!   publication ask one decision ([`JobEnd::decide`]), and the end is told once ([`BackupEnd`]).
//! - `file.solve.record.export` (K2 SM-11) is an export whose bytes the layer makes at the admission
//!   (`layer/record_file.rs`): the service takes the destination and writes them, and reads nothing for them.
//! - `file.log.import` is the explicit commit (ADR-D01.82): its confirm gate and its file check come before the token
//!   is spent, then the commit steps run as `twist.apply`'s do. Before the commit the recovery checkpoint is written
//!   and every playback state is stopped; the commit is one retained move whose word is the legal witness from the
//!   head back to the session's start and along the log's line.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

use super::macro_notes::{self, MACRO_METADATA_ROW, NOTE_PREFIX};
use super::{refused, steps_json, Caller, CommandLayer, Invocation, Job, JobKind, Key, Meta};
use crate::customisation::KeysInForce;
use crate::documents::{
    basis, in_a_folder, joined, Along, BackupEnd, CheckedFile, DocumentKind, Documents, JobEnd, LeftOut, LogFormat, MacroSnap,
    Made, Opened, Reserved, SolveMoment, BACKUP_ROW, BOX_ROW, BRANCH_PATH_UNPROVED, CERTIFICATE_ROW,
    DOCUMENT_CLOSE_ROW, DOCUMENT_COMPILE_ROW, DOCUMENT_NEW_ROW, DOCUMENT_OPEN_ROW, DOCUMENT_SAVE_AS_ROW,
    DOCUMENT_SAVE_ROW, EXIT_ROW, KEYMAP_CHECK_ROW, KEYMAP_EXPORT_ROW, LOG_CHECK_ROW, LOG_EXPORT_ROW, LOG_IMPORT_ROW,
    LOG_SUMMARY_ROW, MACRO_CHECK_ROW, MACRO_EXPORT_ROW, MACRO_IMPORT_ROW, RECORD_FILE_ROW,
};
use crate::forms;
use crate::macros::{macro_record, Macro, MACRO_PREFIX};
use crate::receipt::{code, digest, CancelReason, Completion, CompletionKind, Error, ResultRef, Status};
use crate::store::{Reopen, Store, Transaction};
use crate::table::{Lane, Row, Table};
use crate::token::Secret;
use crate::workspace::{RecordValue, RecordWrite};

/// The words of a backup's `publication` ([`CommandLayer::backup_result`]).
const PUBLISHED: &str = "published";
const UNCERTAIN: &str = "uncertain";
const UNKNOWN: &str = "unknown";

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
    pub(super) results: BTreeMap<String, Value>,
    /// The results of the backups that published or may have, by their jobs.
    backups: BTreeMap<u64, Value>,
    /// The recovery checkpoint the last import wrote before it committed (ADR-D01.82).
    checkpoint: Option<String>,
    /// What the last import left in its file.
    left_out: LeftOut,
    /// What came of the notebooks of the last import's log ([`Documents::take_notebooks`]).
    notebooks: Option<Value>,
    /// Check names and result digests, in completion order.
    pub(super) macro_checks: VecDeque<(String, String)>,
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
            Ok(answer) if unknown(answer) => Status::UnknownOutcome,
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
    end: Arc<JobEnd>,
    /// What a backup's admission said of it: one that breaks after it was let write may be there.
    backup: Option<Value>,
    answer: Option<Result<Value, Error>>,
}

impl Drop for Ending {
    fn drop(&mut self) {
        drop(self.reserved.take());
        let lost = || {
            let error = Error::new(code::ENGINE_LOST, "the document job's thread ended");
            match self.backup.take().filter(|_| !self.end.decide()) {
                Some(admitted) => backup(BackupEnd::Unknown(error), &admitted),
                None => Err(error),
            }
        };
        let answer = self.answer.take().unwrap_or_else(lost);
        let _ = self.publication.set(answer);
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
        let ending = Ending {
            reserved: reserved.clone(),
            publication: publication.clone(),
            end: self.end.clone(),
            backup: (row == BACKUP_ROW).then(|| args.clone()),
            answer: None,
        };
        let (service, name, given, end) = (self.service.clone(), row.to_owned(), args.clone(), self.end.clone());
        let work = move || {
            let mut ending = ending;
            let mut service = service.lock().unwrap_or_else(PoisonError::into_inner);
            ending.answer = Some(answer(service.as_mut(), &name, &given, &ending.reserved, &end).1);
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
        let first = self.end.stop();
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
        DOCUMENT_COMPILE_ROW | LOG_CHECK_ROW | LOG_SUMMARY_ROW | MACRO_CHECK_ROW | KEYMAP_CHECK_ROW => {
            CompletionKind::Query
        }
        _ => CompletionKind::File,
    }
}

/// What `service` answers a document job, whose admission took `reserved` and whose end `end` decides.
fn answer(service: &mut dyn Documents, row: &str, args: &Value, reserved: &Reserved, end: &JobEnd) -> Answer {
    let field = |name: &str| args.get(name).and_then(Value::as_str).unwrap_or_default();
    let answer = match row {
        DOCUMENT_COMPILE_ROW => service.compile(field("document")),
        LOG_CHECK_ROW => service.check(field("file")),
        LOG_SUMMARY_ROW => service.summary(field("file")),
        MACRO_CHECK_ROW => {
            let snap = reserved.inspect(|s: &MacroSnap| s.clone()).unwrap_or_default();
            service.check_macros(field("file"), &snap)
        }
        KEYMAP_CHECK_ROW => match reserved.inspect(|keys: &Arc<dyn KeysInForce>| keys.clone()) {
            Some(keys) => service.check_keys(field("file"), &*keys),
            None => Err(no_keys()),
        },
        BACKUP_ROW => backup(service.backup_reserved(reserved, end.stopped(), &mut || end.decide()), args),
        _ => service.export_reserved(reserved),
    };
    (kind(row), answer)
}

/// The result of a backup that ended as `end` says, with the file and the basis of its admission. One that certainly did
/// not publish has none.
fn backup(end: BackupEnd, admitted: &Value) -> Result<Value, Error> {
    let (publication, manifest, problem) = match end {
        BackupEnd::NotPublished(error) => return Err(error),
        BackupEnd::Published(manifest) => (PUBLISHED, manifest, None),
        BackupEnd::Uncertain(manifest, error) => (UNCERTAIN, manifest, Some(error)),
        BackupEnd::Unknown(error) => (UNKNOWN, Value::Null, Some(error)),
    };
    let text = |s: &str| Value::String(s.to_owned());
    let problem = problem.map(|e| json::object([("code", text(e.code)), ("detail", text(&e.detail))]));
    let mut result = admitted.as_object().cloned().unwrap_or_default();
    result.insert("publication".to_owned(), text(publication));
    result.insert("manifest".to_owned(), manifest);
    result.insert("problem".to_owned(), problem.unwrap_or(Value::Null));
    Ok(Value::Object(result))
}

/// Whether `answer` is a backup's that may or may not be there: its job has no known outcome, though it ended.
fn unknown(answer: &Value) -> bool {
    answer.get("basis").is_some() && answer.get("publication").and_then(Value::as_str) == Some(UNKNOWN)
}

/// Why there is no set of keys to write or to compare with: no overlay is laid, or safe mode leaves it aside.
fn no_keys() -> Error {
    Error::new(
        code::ROW_NOT_BUILT,
        "the customisations are not in use, so there are no keys of yours to save or compare",
    )
}

fn text<'a>(args: &'a BTreeMap<String, Value>, name: &str) -> &'a str {
    args.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Whether `row` runs as a job on the exclusive lane.
pub(super) fn document_job(row: &str) -> bool {
    matches!(row, DOCUMENT_COMPILE_ROW | LOG_CHECK_ROW | LOG_EXPORT_ROW | BACKUP_ROW | RECORD_FILE_ROW)
        || row == CERTIFICATE_ROW
        || matches!(row, LOG_SUMMARY_ROW | MACRO_EXPORT_ROW | MACRO_CHECK_ROW | KEYMAP_EXPORT_ROW | KEYMAP_CHECK_ROW)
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

    /// The open documents with their files, as the host's service knows them.
    pub(super) fn open_documents(&self) -> Vec<Opened> {
        self.docs.service.as_ref().map(|service| service.opened()).unwrap_or_default()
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
            self.keep_answer(Some(late.id), answer.clone());
        }
        self.settle(&key, late.status().expect("its answer is there"));
        self.generation += 1;
    }

    /// What backup `job` published or may have published, `None` for any other: its `file`, the `basis` that it holds, its
    /// `publication` (`published`, `uncertain` when it may be lost all the same, or `unknown`), the service's
    /// `manifest`, and the `problem` of the last two. The receipt of an unknown one is `unknown_outcome` and stays so: it is
    /// for the solver to look at the file, and nothing tries again by itself.
    pub fn backup_result(&self, job: u64) -> Option<&Value> {
        self.docs.backups.get(&job)
    }

    /// Whether backup `job` is certainly there and holds the solve, its workspace and its documents as they are now. Every
    /// action after its admission ends that, also one that an undo took back, and so does a recovery, whose last action may
    /// or may not be in the journal.
    pub fn backup_is_current(&self, job: u64) -> bool {
        let certain = |result: &&Value| result.get("publication").and_then(Value::as_str) == Some(PUBLISHED);
        let result = self.backup_result(job).filter(|_| self.recovery.is_none());
        let Some(result) = result.filter(certain) else { return false };
        let now = self.docs.service.as_ref().and_then(|service| service.backup_moment().ok());
        now.is_some_and(|texts| result.get("basis") == Some(&basis(&self.solve_moment(), &texts)))
    }

    /// [`CommandLayer::open_with_menu_while`] for a history that nobody has seen open yet, such as a restored backup's: it
    /// gives a layer only when every transaction replayed and the store read them all, and never one in recovery. A stop is
    /// heard before the next transaction. Without a layer the store has got nothing, not even an epoch, unless the write of
    /// the epoch is what failed.
    pub fn open_strict(
        kernel: Arc<Kernel>,
        table: Table,
        secret: Secret,
        store: S,
        pin: Option<(Arc<Context>, Menu)>,
        goes_on: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CommandLayer<S>, Error>
    where
        S: Reopen,
    {
        let layer = Self::open_inner(kernel, table, secret, store, pin, super::ahead::helpers(), goes_on)?;
        match &layer.recovery {
            None => Ok(layer),
            Some(error) => Err(error.clone()),
        }
    }

    /// The recovery checkpoint the last `file.log.import` wrote before it committed (ADR-D01.82), while this layer runs.
    pub fn import_checkpoint(&self) -> Option<&str> {
        self.docs.checkpoint.as_deref()
    }

    /// What the last `file.log.import` left in its file, while this layer runs.
    pub fn import_left_out(&self) -> LeftOut {
        self.docs.left_out
    }

    /// What the solver is told after the last `file.log.import`, while this layer runs: what it left in its file
    /// ([`LeftOut::told`]), and what came of the notebooks of its log ([`Documents::take_notebooks`]).
    pub fn import_told(&self) -> Value {
        let left = self.docs.left_out.told().into_iter().map(|(name, value)| (name.to_owned(), value));
        let more = self.docs.notebooks.as_ref().and_then(Value::as_object).cloned();
        joined(Value::Object(left.collect()), more.unwrap_or_default())
    }

    // ----- availability and admission -----

    /// The argument-independent gates of a document or log row: the host's service, the exclusive lane for a job, and
    /// for the import the commit lane and Jumble off.
    pub(super) fn document_gates(&self, row: &Row) -> Result<(), Error> {
        self.documents_needed(&row.id)?;
        if row.id == BACKUP_ROW {
            return self.backup_gate(row);
        }
        if row.id == RECORD_FILE_ROW {
            return self.lifecycle_gate(row);
        }
        if matches!(&*row.id, KEYMAP_EXPORT_ROW | KEYMAP_CHECK_ROW) && self.keys.is_none() {
            return Err(no_keys());
        }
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
        if row.id == MACRO_IMPORT_ROW {
            return self.import_macros(caller, invocation, request);
        }
        if row.id == BACKUP_ROW {
            return self.admit_backup(caller, invocation, row, args);
        }
        if row.id == BOX_ROW {
            return self.set_box(caller, invocation, request, args);
        }
        if document_job(&row.id) {
            self.exclusive_free()?;
            let made = (row.id == RECORD_FILE_ROW).then(|| self.record_file(&invocation.args)).transpose()?;
            let dest = text(args, "destination");
            let m_exp = (row.id == MACRO_EXPORT_ROW).then(|| self.macro_export(&args["macros"], dest)).transpose()?;
            let certificate = (row.id == CERTIFICATE_ROW).then(|| self.certificate(&invocation.args)).transpose()?;
            let (id, reserved) = if let Some((certificate, record)) = certificate {
                let service = self.docs.service.as_mut().expect("checked above");
                let r = service.reserve_certificate(certificate, dest)?;
                self.certificate_hands_out(&record);
                (self.next_job(), r)
            } else if let Some(made) = made {
                let r = self.docs.service.as_mut().expect("checked above").reserve_made(made, dest)?;
                (self.next_job(), r)
            } else if let Some(export) = m_exp {
                let r = self.docs.service.as_mut().expect("checked above").reserve_macro_export(export, dest)?;
                (self.next_job(), r)
            } else if row.id == KEYMAP_EXPORT_ROW {
                let made = self.key_file(&args["keymap"], dest)?;
                let r = self.docs.service.as_mut().expect("checked above").reserve_made(made, dest)?;
                (self.next_job(), r)
            } else if row.id == KEYMAP_CHECK_ROW {
                let keys = self.keys.clone().ok_or_else(no_keys)?;
                (self.next_job(), Reserved::new(keys))
            } else if row.id == MACRO_CHECK_ROW {
                let id = self.next_job();
                (id, Reserved::new(self.macro_library_snapshot(id)))
            } else if row.id == LOG_EXPORT_ROW {
                let format = LogFormat::named(text(args, "format"))
                    .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`format` is a LogFormat"))?;
                let service = self.docs.service.as_mut().expect("checked above");
                let ticked = |name: &str| args.get(name) == Some(&Value::Bool(true));
                let along = Along { notebooks: ticked("notebooks"), plan_notes: ticked("plan_notes") };
                let r = service.reserve_along(format, dest, along)?;
                (self.next_job(), r)
            } else {
                (self.next_job(), Reserved::default())
            };
            return Ok(self.queue_document_job(id, caller, invocation, invocation.args.clone(), reserved));
        }
        if row.id == EXIT_ROW {
            self.pause_before_exit();
        }
        let service = self.docs.service.as_mut().expect("checked above");
        let (kind, answer) = match row.id.as_str() {
            DOCUMENT_NEW_ROW => {
                let Some(kind) = DocumentKind::named(text(args, "kind")) else {
                    return refused(code::ARGUMENT_FORM, "`kind` is `log`, `script` or `notebook`");
                };
                (CompletionKind::App, service.create(kind)?)
            }
            DOCUMENT_OPEN_ROW => {
                let answer = service.open(text(args, "file"))?;
                (CompletionKind::File, self.put_in_box(invocation, None, answer))
            }
            DOCUMENT_SAVE_ROW => (CompletionKind::File, service.save(text(args, "document"))?),
            DOCUMENT_SAVE_AS_ROW => {
                let document = text(args, "document");
                let old = service.opened().into_iter().find(|of| of.document == document).and_then(|of| of.file);
                let answer = service.save_as(document, text(args, "destination"))?;
                (CompletionKind::File, self.put_in_box(invocation, old.as_deref(), answer))
            }
            DOCUMENT_CLOSE_ROW => {
                let discard = args.get("discard") == Some(&Value::Bool(true));
                (CompletionKind::App, service.close(text(args, "document"), discard)?)
            }
            EXIT_ROW => {
                let answer = service.exit()?;
                self.timer.exited = true;
                (CompletionKind::App, answer)
            }
            other => return refused(code::ROW_NOT_BUILT, format!("`{other}` is not a document row")),
        };
        Ok((None, self.document_answer(kind, None, answer)))
    }

    /// The file of the solver's own keys as they are now, which `keymap` must still name.
    fn key_file(&self, keymap: &Value, destination: &str) -> Result<Made, Error> {
        let keys = self.keys.as_ref().ok_or_else(no_keys)?;
        if self.keymap_reference().as_ref() != Some(keymap) {
            return Err(Error::new(code::REVISION_CHANGED, "your keys changed since this was asked for"));
        }
        Ok(keys.file(destination))
    }

    fn queue_document_job(
        &mut self,
        id: u64,
        caller: &Caller,
        invocation: &Invocation,
        args: Value,
        reserved: Reserved,
    ) -> (Option<u64>, Status) {
        if let Some(worker) = &mut self.docs.worker {
            // Its wait for an earlier thread, if there is one, begins now.
            worker.waits(id);
        }
        let kind = JobKind::Document { row: invocation.row.clone(), args, reserved };
        let (command, scope) = (invocation.command.clone(), caller.scope());
        self.jobs.push_back(Job { id, command, scope, lane: Lane::Exclusive, kind });
        self.generation += 1;
        (Some(id), Status::Running(id))
    }

    /// Whether a backup can be made now: the service makes one, on a worker, of an open solve whose head is the recorded
    /// one, and neither the exclusive lane nor a commit is in the way.
    fn backup_gate(&self, row: &Row) -> Result<(), Error> {
        match (&self.docs.service, &self.docs.worker) {
            (Some(service), Some(_)) => service.backup_ready()?,
            _ => return Err(Error::new(code::ROW_NOT_BUILT, format!("`{}` needs the host's document worker", row.id))),
        }
        self.lifecycle_gate(row)?;
        self.commit_lane()
    }

    /// The solve's half of a backup's basis, now.
    fn solve_moment(&self) -> SolveMoment {
        let at = self.position();
        let pinned = |twists: &crate::twist::Twists| (twists.menu.identity.clone(), twists.menu.order.clone());
        SolveMoment {
            revision: at.revision,
            order: at.order,
            moves: at.moves,
            layout: at.layout,
            desk: at.desk,
            protected: self.locked_orbits().to_vec(),
            policy: self.policy,
            menu: self.twists.as_ref().map(pinned),
        }
    }

    /// `file.session.backup {session, destination}` (K2 P9), the solver's alone. Refused, writing and keeping nothing: a
    /// recovery and a run before this; what [`CommandLayer::backup_gate`] says; another session than the open one
    /// (`KN4:input.unknown_session`); a `destination` that is not a file of an opened folder, a path among them
    /// (`KN5:input.argument_form`); and the service's own refusal, which is that the folder is not open or another has the
    /// file. The job's number is of this opening alone.
    fn admit_backup(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        self.backup_gate(row)?;
        if text(args, "session") != self.revision.session {
            return refused(code::UNKNOWN_SESSION, "another session is open");
        }
        let destination = text(args, "destination");
        if !in_a_folder(destination) {
            return refused(code::ARGUMENT_FORM, "`destination` names a file of an opened folder, not a path");
        }
        let solve = self.solve_moment();
        let service = self.docs.service.as_mut().expect("the gate looked");
        let (texts, reserved) = service.reserve_backup(&solve, destination)?;
        let id = self.next_opening_job()?;
        let admitted =
            json::object([("file", Value::String(destination.to_owned())), ("basis", basis(&solve, &texts))]);
        Ok(self.queue_document_job(id, caller, invocation, admitted, reserved))
    }

    /// Keeps an answer for [`CommandLayer::document_result`], and a backup's for [`CommandLayer::backup_result`] too.
    fn keep_answer(&mut self, job: Option<u64>, answer: Value) {
        if let Some(job) = job.filter(|_| answer.get("basis").is_some()) {
            self.docs.backups.insert(job, answer.clone());
        }
        self.docs.results.insert(digest(&answer), answer);
    }

    /// A completion whose result digests `answer`, which the layer keeps for [`CommandLayer::document_result`].
    fn document_answer(&mut self, kind: CompletionKind, job: Option<u64>, answer: Value) -> Status {
        let result = ResultRef { job, digest: digest(&answer) };
        self.keep_answer(job, answer);
        Status::Completed(Completion { kind, revision: self.revision.clone(), result: Some(result) })
    }

    /// Runs a document job and settles its receipt: `completed(query)` for a compile or a check, `completed(file)` for
    /// an export or a backup, `unknown_outcome` for a backup that may or may not be there, or `failed` with the service's
    /// error. A job that the worker still runs stays in the queue
    /// ([`CommandLayer::keep_document_job`]).
    pub(super) fn run_document_job(&mut self, id: u64, key: &Key, row: &str, args: &Value, reserved: &Reserved) {
        if let Err(error) = self.documents_needed(row) {
            self.settle(key, Status::Failed(error));
            return;
        }
        let answered = match (&mut self.docs.worker, &mut self.docs.service) {
            (Some(worker), _) => worker.answer(id, row, args, reserved),
            (None, service) => {
                service.as_mut().map(|service| answer(service.as_mut(), row, args, reserved, &JobEnd::default()))
            }
        };
        let Some((kind, answer)) = answered else {
            let kind = JobKind::Document { row: row.to_owned(), args: args.clone(), reserved: reserved.clone() };
            let (scope, command) = key.clone();
            self.docs.held = Some(Job { id, command, scope, lane: Lane::Exclusive, kind });
            return;
        };
        let status = match answer {
            Ok(answer) if unknown(&answer) => {
                self.keep_answer(Some(id), answer);
                Status::UnknownOutcome
            }
            Ok(answer) => {
                if row == MACRO_CHECK_ROW {
                    if let Some(name) = answer.get("check").and_then(Value::as_str) {
                        self.docs.macro_checks.push_back((name.to_owned(), digest(&answer)));
                        if self.docs.macro_checks.len() > crate::documents::MACRO_CHECKS {
                            let (_, old) = self.docs.macro_checks.pop_front().unwrap();
                            self.docs.results.remove(&old);
                        }
                    }
                }
                self.document_answer(kind, Some(id), answer)
            }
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
    /// log's preferences are not applied: the layer holds none, and the service keeps the current ones. Once it is
    /// committed, the service opens the log's notebooks as new documents ([`Documents::take_notebooks`]): they are none of
    /// the commit, and an undo of it leaves them open.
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
        let derived = self.turned(&self.current, &recipe, &self.locks())?.free()?;
        if derived.state.digest() != plan.state {
            return refused(code::STATE_HASH_MISMATCH, "the log's line does not reach its saved state");
        }
        self.pause_timer()?;
        let service = self.docs.service.as_mut().expect("checked at admission");
        let checkpoint = match service.checkpoint() {
            Ok(name) => name,
            Err(error) => return Ok((None, Status::Failed(error))),
        };
        self.docs.checkpoint = Some(checkpoint);
        (self.docs.left_out, self.docs.notebooks) = (plan.left_out, None);
        if let Err(error) = self.stop_playbacks_for_import() {
            return Ok((None, Status::Failed(error)));
        }
        let meta = Meta::of(caller, invocation, request);
        let adoption = self.commit_adoption(meta, recipe, derived.state, derived.word, None);
        let ended = self.transact(adoption);
        if matches!(ended, Ok((_, Status::Committed(_)))) {
            let service = self.docs.service.as_mut().expect("checked at admission");
            self.docs.notebooks = Some(service.take_notebooks(&checked));
        }
        ended
    }

    fn import_macros(&mut self, caller: &Caller, inv: &Invocation, req: &str) -> Result<(Option<u64>, Status), Error> {
        let ok = |c: bool, k: &'static str, m: &str| c.then_some(()).ok_or_else(|| Error::new(k, m));
        let ch = inv.args.get("checked").and_then(CheckedFile::from_macro_json);
        let (checked, check_id) = ch.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "bad `checked`"))?;
        ok(inv.args.get("confirm") == Some(&Value::Bool(true)), code::CONFIRMATION_REQUIRED, "needs confirm")?;
        let (leave, rename) = parse_resolutions(&inv.args)?;
        let held = self.docs.macro_checks.iter().any(|(name, _)| name == check_id);
        ok(held, code::RESULT_GONE, "no such check")?;
        let (p_ch, p_chk, p_solve, p_lib, full_id, menu_id, entries, parts) =
            self.docs.service.as_mut().expect("checked").macro_import_plan(&checked, check_id)?;
        let menu = self.twists.as_ref().map(|t| t.context.identity(Some(&*t.menu)));
        ok(p_ch == checked && p_chk == check_id, code::STATE_HASH_MISMATCH, "plan mismatch")?;
        ok(p_solve == self.completion.solve, code::REVISION_CHANGED, "solve changed")?;
        ok(p_lib == self.macro_library_snapshot(0).library, code::REVISION_CHANGED, "library changed")?;
        ok(full_id == self.kernel.identity() && menu_id == menu, c600_kernel::codes::IDENTITY_MISMATCH, "wrong model")?;
        let names: BTreeSet<&str> = entries.iter().map(|((m, _, _), _)| m.name.as_str()).collect();
        ok(leave.iter().chain(rename.keys()).all(|n| names.contains(n.as_str())), code::ARGUMENT_FORM, "unknown name")?;
        let (mut records, mut kept, mut targets) = (Vec::new(), BTreeMap::<&str, &Arc<str>>::new(), BTreeSet::new());
        for ((m, note, prov), needed) in &entries {
            if leave.contains(&m.name) {
                continue;
            }
            let target = rename.get(&m.name).unwrap_or(&m.name);
            ok(targets.insert(target.clone()), code::SAVED_SET_EXISTS, "duplicate target")?;
            let rec = macro_record(target);
            if let Some(ex) = self.record(&rec) {
                let same = Macro::from_payload(&ex.payload)
                    .is_some_and(|e| e.alphabet == m.alphabet && e.identity == m.identity && e.literal == m.literal);
                ok(same, code::SAVED_SET_EXISTS, "conflict")?;
                continue;
            }
            if let Some(r) = &self.provenance {
                r.check(prov.as_bytes())?;
            }
            for d in needed {
                let p = parts.get(d).ok_or_else(|| Error::new(code::PROVENANCE_INCOMPATIBLE, "no part"))?;
                if kept.insert(d.as_str(), p).is_none() {
                    self.provenance.as_ref().map_or(Ok(()), |r| r.check(p.as_bytes()))?;
                }
            }
            let mut src = BTreeMap::from([("import".into(), Value::String(checked.sha256.clone()))]);
            src.extend(m.source.get("ways").map(|w| ("ways".into(), w.clone())));
            let start = if m.start.is_empty() { self.state_digest().to_owned() } else { m.start.clone() };
            let mac = Macro { name: target.clone(), start, source: Value::Object(src), ..m.clone() };
            let val = RecordValue { payload: mac.to_payload(), provenance: prov.clone() };
            records.push(RecordWrite { name: rec, value: Some(val) });
            if note.tile.is_some() || !note.note.is_empty() {
                let nr = format!("{NOTE_PREFIX}{target}");
                let tile = note.tile.map_or(Value::Null, macro_notes::Tile::to_json);
                let payload = json::object([("note", Value::String(note.note.clone())), ("tile", tile)]);
                let provenance = format!("{MACRO_METADATA_ROW}/{nr}/{}", digest(&payload));
                records.push(RecordWrite { name: nr, value: Some(RecordValue { payload, provenance }) });
            }
        }
        let blocks: Vec<String> = kept
            .into_iter()
            .filter(|(d, _)| !self.blocks.contains_key(*d))
            .map(|(_, p)| p.as_ref().to_owned())
            .collect();
        records.sort_by(|a, b| a.name.cmp(&b.name));
        let res = digest(&Value::Array(records.iter().map(RecordWrite::to_json).collect()));
        let writes = self.checked_writes(MACRO_IMPORT_ROW, &res, Cow::Owned(records))?;
        let job = self.next_job();
        let mut adoption = self.workspace_adoption(Meta::of(caller, inv, req), job, writes, None);
        (adoption.transaction.confirm, adoption.transaction.blocks) = (true, blocks);
        self.transact(adoption)
    }

    pub(super) fn replay_macro_import(&self, stored: &Transaction) -> Result<(), String> {
        let res = digest(&Value::Array(stored.records.iter().map(RecordWrite::to_json).collect()));
        if !stored.confirm || stored.result.as_deref() != Some(res.as_str()) {
            return Err("macro import lacks confirmation or result".into());
        }
        let mut imported = BTreeSet::new();
        for RecordWrite { name, value } in &stored.records {
            let Some(val) = value else { return Err(format!("cleared `{name}`")) };
            if let Some(short) = name.strip_prefix(MACRO_PREFIX) {
                let imp = json::parse(val.provenance.as_bytes()).ok();
                let imp = imp.and_then(|b| b.get("producer")?.get("kind")?.as_str().map(|k| k == "import"));
                let ok = self.record(name).is_none()
                    && Macro::from_payload(&val.payload).is_some_and(|m| m.name == short)
                    && crate::store::block_reads(&val.provenance)
                    && imp == Some(true);
                ok.then(|| imported.insert(short)).ok_or_else(|| format!("invalid imported macro `{name}`"))?;
            } else if !name.starts_with(NOTE_PREFIX) || macro_notes::read(name, val).is_none() {
                return Err(format!("macro import wrote `{name}`"));
            }
        }
        let orphan =
            stored.records.iter().any(|w| w.name.strip_prefix(NOTE_PREFIX).is_some_and(|s| !imported.contains(s)));
        (!orphan).then_some(()).ok_or_else(|| "orphan macro note".into())
    }
}

fn parse_resolutions(args: &Value) -> Result<(BTreeSet<String>, BTreeMap<String, String>), Error> {
    let (mut leave, mut rename, err) =
        (BTreeSet::new(), BTreeMap::new(), || Error::new(code::ARGUMENT_FORM, "bad args"));
    for x in args.get("leave_out").map(|l| l.as_array().ok_or_else(err)).transpose()?.into_iter().flatten() {
        let n = x.as_str().filter(|s| !s.is_empty()).ok_or_else(err)?;
        leave.insert(n.to_owned()).then_some(()).ok_or_else(err)?;
    }
    for (k, v) in args.get("rename").map(|m| m.as_object().ok_or_else(err)).transpose()?.into_iter().flatten() {
        let to = v.as_str().filter(|s| !s.is_empty() && !k.is_empty() && !leave.contains(k)).ok_or_else(err)?;
        rename.insert(k.clone(), to.to_owned());
    }
    Ok((leave, rename))
}
