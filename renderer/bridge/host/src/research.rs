//! The research session (K2's package P8): a separate session with the research profile in the same process.
//!
//! - The session owns its own [`JournalStore`] on [`FsDisk`] in the folder the caller names (P2 owns lifecycle folder
//!   placement later), its own [`CommandLayer`] with [`Profile::Research`], [`panel::table`], its own per-launch
//!   [`Secret`], [`Shell`], [`Grant`], [`panel::Host`], and off-thread worker. Nothing of it crosses to or from the
//!   solver's session (`ShellHost::turns`, its keys, tokens, words, previews, jobs or receipts).
//! - [`panel::Host::serve`]'s profile check (`Profile::Research`) is not relaxed: reopening a solving session folder
//!   here is refused with `LG3:capability.grant_mismatch`.
//! - The eleven built rows ([`panel::ROWS`]) run off the frame thread as jobs with cooperative cancellation; earlier
//!   valid results stay until a newer run completes. Each answer carries its command revision and research-data
//!   digest, and is marked stale whenever either moves. Rows that are not built say so plainly; solving and Jumble
//!   rows are refused here so research stays apart from solving Jumble.
//! - `research.obligation.export` is routed as built and is not extended; no label is added here.
//!
//! The host calls [`pump`] wherever it polls ([`crate::m6h_pump`], [`crate::m6h_frame`]), and folds [`jobs`],
//! [`results`] and [`cancel`] into the shell's one list of jobs ([`crate::results`]) under the owner
//! [`M6H_JOB_RESEARCH`].

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;

use c600_command::{
    code as cmd_code, CancelReason, CommandLayer, Profile, ProgramJob, Receipt, Revision, Secret, Shell, Status,
    JOB_STOP_ROW,
};
use c600_kernel::json::{self, Value};
use c600_research::panel::{self, Computed, Grant, Host, Loaded, Read, ANSWERS, D2, H08_ROWS, ROWS};
use c600_research::Cancel;
use c600_session::disk::FsDisk;
use c600_session::persist::codec::Json as Fp5;
use c600_session::JournalStore;

use crate::results::{JobRow, Refusal, ResultRow, M6H_JOB_RESEARCH, RESULTS, RESULTS_VERSION, VALUES};
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

const RESEARCH_SUBDIR: &str = "research";
const SESSION_NAME: &str = "research";
const WORKER_STOPPED: &str = "m6h:research.worker_stopped";
const JOB_NOT_LIVE: &str = "m6h:job.not_live";
const GRANT_MISMATCH: &str = "LG3:capability.grant_mismatch";

/// A worker thread that runs one research program job at a time off the frame thread.
struct Worker {
    to: Option<Sender<(Host<'static>, ProgramJob)>>,
    from: Receiver<(Host<'static>, Result<Computed, ProgramJob>)>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start() -> Result<Worker, String> {
        let (to, inbox) = channel::<(Host<'static>, ProgramJob)>();
        let (outbox, from) = channel::<(Host<'static>, Result<Computed, ProgramJob>)>();
        let thread = std::thread::Builder::new()
            .name("c600-shell-research".to_owned())
            .spawn(move || {
                while let Ok((mut host, job)) = inbox.recv() {
                    let result = host.compute(job);
                    if outbox.send((host, result)).is_err() {
                        return;
                    }
                }
            })
            .map_err(|error| format!("the research worker thread did not start: {error}"))?;
        Ok(Worker { to: Some(to), from, thread: Some(thread) })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.to.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The research job currently running on the worker thread.
struct InFlight {
    job: u64,
    cancel: Cancel,
}

/// A frame-thread mirror of one completed answer, so [`m6h_research_read`] never waits while a later job runs.
struct CachedAnswer {
    research: String,
    value: Fp5,
    digest: String,
}

/// The latest valid completed result for one research row; a cancelled or failed run leaves it intact.
struct ValidSnapshot {
    command: String,
    request: String,
    job: u64,
    digest: String,
    revision: Revision,
    research: String,
}

/// An open research session on disk, separate from the solving session.
struct Session {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    /// Owned here while idle; moved to `worker` while one job runs.
    host: Option<Host<'static>>,
    worker: Worker,
    in_flight: Option<InFlight>,
    /// File grants added while a job ran, applied as soon as `host` returns.
    pending_grants: Vec<Grant>,
    /// Cached `host.research()` digest so reads stay non-blocking while a job is in flight.
    research_digest: String,
    /// Cached `host.restored()` summary from open/reopen.
    restored: Fp5,
    /// Receipts issued by this research session, keyed by `(command, request)`.
    receipts: BTreeMap<(String, String), Receipt>,
    /// Row metadata by job ID for result attribution.
    by_job: BTreeMap<u64, (String, String, String)>,
    /// Completed answers mirrored for non-blocking reads while a later job runs.
    answers: BTreeMap<u64, CachedAnswer>,
    /// Finished research job results, oldest first, for [`results`].
    results: VecDeque<ResultRow>,
    /// Latest valid completed result per row, kept while a new job loads, fails or is cancelled.
    last_valid: BTreeMap<String, ValidSnapshot>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(in_flight) = self.in_flight.take() {
            in_flight.cancel.cancel();
        }
        // `worker` drops before `layer` (field declaration order? No: `layer` is before `worker`), so wait for the
        // worker explicitly before `layer` releases its journal lock.
        drop(self.worker.to.take());
        if let Some(thread) = self.worker.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Session {
    fn open(loaded: Loaded, folder: &Path, reopen: bool) -> Result<Session, Failure> {
        if reopen {
            if !folder.is_dir() {
                return Err((
                    M6H_E_SESSION,
                    "the research session folder does not exist; a reopen needs the session's folder".to_owned(),
                ));
            }
        } else if std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some()) {
            return Err((
                M6H_E_SESSION,
                "the research session folder is not empty; open a fresh folder or reopen it".to_owned(),
            ));
        }
        let disk = FsDisk::new(folder).map_err(|error| (M6H_E_SESSION, format!("the research folder: {error}")))?;
        let store = if reopen {
            JournalStore::open(Box::new(disk))
        } else {
            JournalStore::create(Box::new(disk))
        }
        .map_err(|error| (M6H_E_SESSION, format!("the research journal: {error:?}")))?;
        let secret = Secret::launch();
        let kernel = loaded.kernel().clone();
        let mut layer = if reopen {
            CommandLayer::open(kernel, panel::table(), secret.clone(), store)
                .map_err(|error| (M6H_E_SESSION, format!("the research session did not reopen: {error:?}")))?
        } else {
            let solved = kernel.solved();
            let none = kernel
                .protected_set(&[])
                .map_err(|error| (M6H_E_SESSION, format!("the research protected set: {error:?}")))?;
            CommandLayer::new_with_profile(
                kernel,
                panel::table(),
                secret.clone(),
                store,
                SESSION_NAME,
                solved,
                none,
                Profile::Research,
            )
        };
        if let Some(recovery) = layer.recovery() {
            return Err((M6H_E_SESSION, format!("the research session opened in recovery: {recovery:?}")));
        }
        c600_tools::workspace::install(&mut layer);
        let mut host = Host::owned(loaded, Grant::new());
        // The profile check of `panel::Host::serve` is never relaxed.
        host.serve(&mut layer).map_err(|error| (M6H_E_HOST, format!("{}: {}", error.code, error.detail)))?;
        host.restore(&layer, &folder.join(RESEARCH_SUBDIR));
        let research_digest = host.research();
        let restored = host.restored().clone();
        let worker = Worker::start().map_err(|error| (M6H_E_HOST, error))?;
        Ok(Session {
            layer,
            shell: Shell::new(secret, SESSION_NAME),
            host: Some(host),
            worker,
            in_flight: None,
            pending_grants: Vec::new(),
            research_digest,
            restored,
            receipts: BTreeMap::new(),
            by_job: BTreeMap::new(),
            answers: BTreeMap::new(),
            results: VecDeque::new(),
            last_valid: BTreeMap::new(),
        })
    }

    /// Launches the next queued program job on the worker thread if the worker is idle. Never blocks.
    fn dispatch(&mut self) {
        if self.in_flight.is_some() || self.host.is_none() {
            return;
        }
        let Some(job) = self.layer.take_program_job() else { return };
        let mut host = self.host.take().expect("checked above");
        let cancel = Cancel::new();
        host.set_stopper(cancel.clone());
        let job_id = job.job;
        let sent = self.worker.to.as_ref().map(|to| to.send((host, job)));
        match sent {
            Some(Ok(())) => {
                self.in_flight = Some(InFlight { job: job_id, cancel });
            }
            Some(Err(error)) => {
                let (host, job) = error.0;
                let failed = c600_command::Error::new(WORKER_STOPPED, "the research worker stopped");
                let _ = self.layer.finish_program_job_with(job.job, Err(failed));
                self.research_digest = host.research();
                self.host = Some(host);
            }
            None => {}
        }
    }

    /// Collects a finished job from the worker thread without waiting, reports it to the research layer, applies any
    /// grants queued meanwhile, and starts the next queued job.
    fn pump(&mut self) -> Result<(), Refusal> {
        if self.in_flight.is_some() {
            match self.worker.from.try_recv() {
                Ok((mut host, computed)) => {
                    self.in_flight = None;
                    self.land(&mut host, computed);
                    for grant in self.pending_grants.drain(..) {
                        host.grant_mut().add(grant);
                    }
                    self.research_digest = host.research();
                    self.host = Some(host);
                }
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    self.in_flight = None;
                    return Err(Refusal::new(WORKER_STOPPED, "the research worker stopped"));
                }
            }
        } else if let Some(host) = self.host.as_mut() {
            if !self.pending_grants.is_empty() {
                for grant in self.pending_grants.drain(..) {
                    host.grant_mut().add(grant);
                }
                self.research_digest = host.research();
            }
        }
        self.dispatch();
        Ok(())
    }

    /// Reports one finished worker computation to the research layer and records its answer if it completed.
    fn land(&mut self, host: &mut Host<'static>, computed: Result<Computed, ProgramJob>) {
        let Ok(computed) = computed else { return };
        let receipt = host.finish(&mut self.layer, computed);
        let Some(receipt) = receipt else { return };
        self.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt.clone());
        let Status::Completed(ref completion) = receipt.status else { return };
        let Some(ref res) = completion.result else { return };
        let read = host.read(&self.layer, &receipt);
        let Some(answer) = read.answer else { return };
        let stored_research =
            answer.get("research").and_then(Fp5::as_text).map(str::to_owned).unwrap_or_else(|| host.research());
        let job_id = res.job.or(receipt.job).unwrap_or(0);
        self.answers.insert(
            job_id,
            CachedAnswer { research: stored_research.clone(), value: answer.clone(), digest: res.digest.clone() },
        );
        while self.answers.len() > ANSWERS {
            self.answers.pop_first();
        }
        let row_name = self
            .by_job
            .get(&job_id)
            .map(|(_, _, row)| row.clone())
            .or_else(|| answer.get("row").and_then(Fp5::as_text).map(str::to_owned));
        let row = ResultRow {
            owner: M6H_JOB_RESEARCH,
            job: job_id,
            command: receipt.command.clone(),
            request: receipt.request.clone(),
            row: row_name.clone(),
            kind: "program_value",
            digest: res.digest.clone(),
            state: stored_research.clone(),
            value: Some(fp5_to_value(&answer)),
        };
        self.keep_result(row);
        if let Some(name) = row_name {
            self.last_valid.insert(
                name,
                ValidSnapshot {
                    command: receipt.command,
                    request: receipt.request,
                    job: job_id,
                    digest: res.digest.clone(),
                    revision: completion.revision.clone(),
                    research: stored_research,
                },
            );
        }
    }

    fn keep_result(&mut self, row: ResultRow) {
        self.results.retain(|kept| {
            !(kept.owner == row.owner
                && kept.command == row.command
                && kept.request == row.request
                && kept.digest == row.digest)
        });
        self.results.push_back(row);
        while self.results.len() > RESULTS {
            self.results.pop_front();
        }
        if self.results.len() > VALUES {
            let old = self.results.len() - VALUES;
            self.results[old - 1].value = None;
        }
    }

    fn add_grant(&mut self, grant: Grant) {
        if let Some(host) = self.host.as_mut() {
            host.grant_mut().add(grant);
            self.research_digest = host.research();
        } else {
            self.pending_grants.push(grant);
        }
    }

    fn live_jobs(&self) -> Vec<JobRow> {
        let running_id = self.in_flight.as_ref().map(|in_flight| in_flight.job);
        self.layer
            .live_jobs()
            .into_iter()
            .map(|live| JobRow {
                owner: M6H_JOB_RESEARCH,
                job: live.id,
                command: live.command,
                request: live.request,
                row: Some(live.row),
                running: live.running || running_id == Some(live.id),
            })
            .collect()
    }

    fn cancel(&mut self, job: u64) -> Result<(), Refusal> {
        if !self.layer.live_jobs().iter().any(|live| live.id == job) {
            return Err(Refusal::new(JOB_NOT_LIVE, format!("the research job {job} is not live")));
        }
        if let Some(in_flight) = &self.in_flight {
            if in_flight.job == job {
                in_flight.cancel.cancel();
            }
        }
        let args = json::object([("job", Value::Int(job as i64))]);
        let receipt = self
            .shell
            .invoke(&mut self.layer, JOB_STOP_ROW, args)
            .map_err(|error| Refusal::new(error.code, error.detail))?;
        if let Status::Refused(error) | Status::Failed(error) = receipt.status {
            return Err(Refusal::new(error.code, error.detail));
        }
        if let Some((command, request, _)) = self.by_job.get(&job).cloned() {
            if let Some(updated) = self.layer.outcome(&command, &request) {
                self.receipts.insert((command, request), updated);
            }
        }
        Ok(())
    }

    /// Reads `receipt`'s D2 state and answer without blocking: uses [`Host::read`] when idle, or the frame-thread
    /// mirror when a later job is running on the worker.
    fn read(&self, receipt: &Receipt) -> Read {
        if let Some(host) = &self.host {
            return host.read(&self.layer, receipt);
        }
        let now = self.layer.outcome(&receipt.command, &receipt.request).unwrap_or_else(|| receipt.clone());
        let status = now.status.name();
        let (state, answer) = match &now.status {
            Status::Accepted | Status::Running(_) => (D2::Loading { job: now.job }, None),
            Status::Completed(completion) => {
                let stored = completion
                    .result
                    .as_ref()
                    .and_then(|result| Some((result, self.answers.get(&result.job?)?)))
                    .filter(|(result, stored)| stored.digest == result.digest);
                match stored {
                    None => (D2::Error { code: cmd_code::RESULT_GONE }, None),
                    Some((_, stored)) => {
                        let research_moved = stored.research != self.research_digest;
                        let state = if completion.revision != *self.layer.revision() || research_moved {
                            D2::Stale { at: Some(completion.revision.clone()), research_moved }
                        } else if answer_empty(stored.value.get("answer")) {
                            D2::Empty
                        } else {
                            D2::Current
                        };
                        (state, Some(stored.value.clone()))
                    }
                }
            }
            Status::Refused(error) | Status::Failed(error) if error.code.contains(":busy.") => {
                (D2::Busy { code: error.code }, None)
            }
            Status::Refused(error) | Status::Failed(error) => (D2::Error { code: error.code }, None),
            Status::Cancelled(CancelReason::ReplacedRevision | CancelReason::Superseded(_)) => {
                (D2::Stale { at: None, research_moved: false }, None)
            }
            Status::Cancelled(CancelReason::ByUser) => (D2::Error { code: cmd_code::BY_USER }, None),
            Status::Cancelled(CancelReason::Budget) => (D2::Error { code: cmd_code::BUDGET_CEILING }, None),
            Status::Committed(_) | Status::UnknownOutcome => (D2::Error { code: cmd_code::RESULT_GONE }, None),
        };
        Read { status, state, answer }
    }
}

/// The research session a handle holds.
#[derive(Default)]
pub struct Research {
    session: Option<Session>,
    /// Cached engines loaded from the handle's assets folder, reused across close/reopen on the same handle.
    loaded: Option<(PathBuf, Loaded)>,
}

impl Research {
    fn loaded(&mut self, assets: &Path) -> Result<Loaded, Failure> {
        if let Some((path, loaded)) = &self.loaded {
            if path == assets {
                return Ok(loaded.clone());
            }
        }
        let loaded =
            Loaded::load(assets).map_err(|refusal| (M6H_E_HOST, format!("{}: {}", refusal.code, refusal.message)))?;
        self.loaded = Some((assets.to_path_buf(), loaded.clone()));
        Ok(loaded)
    }

    fn session_mut(&mut self) -> Result<&mut Session, Failure> {
        self.session.as_mut().ok_or_else(|| (M6H_E_SESSION, "no research session is open".to_owned()))
    }
}

// ----- host integration hooks (called by lib.rs and results.rs)

/// Takes what the research worker finished. Runs on the frame thread and never waits.
pub fn pump(state: &mut Research) -> Result<(), Refusal> {
    match state.session.as_mut() {
        Some(session) => session.pump(),
        None => Ok(()),
    }
}

/// The live research jobs, each with the owner `M6H_JOB_RESEARCH`.
pub fn jobs(state: &Research) -> Result<Vec<JobRow>, Refusal> {
    match state.session.as_ref() {
        Some(session) => Ok(session.live_jobs()),
        None => Ok(Vec::new()),
    }
}

/// The finished research jobs' results, oldest first. Each result's `state` is the research-data digest it was made
/// against (see `m6h_research_read` for full revision + research-digest staleness).
pub fn results(state: &Research) -> Result<Vec<ResultRow>, Refusal> {
    match state.session.as_ref() {
        Some(session) => Ok(session.results.iter().cloned().collect()),
        None => Ok(Vec::new()),
    }
}

/// The research-data digest that the open session's results are judged against; none without an open session.
pub fn current(state: &Research) -> Option<String> {
    state.session.as_ref().map(|session| session.research_digest.clone())
}

/// Cancels the live research job `job`; earlier valid results stay.
pub fn cancel(state: &mut Research, job: u64) -> Result<(), Refusal> {
    let Some(session) = state.session.as_mut() else {
        return Err(Refusal::new(JOB_NOT_LIVE, format!("the research job {job} is not live")));
    };
    session.cancel(job)
}

// ----- JSON helpers

fn fp5_to_value(value: &Fp5) -> Value {
    match value {
        Fp5::Null => Value::Null,
        Fp5::Bool(b) => Value::Bool(*b),
        Fp5::Int(n) => Value::Int(*n),
        Fp5::Text(s) => Value::String(s.clone()),
        Fp5::List(items) => Value::Array(items.iter().map(fp5_to_value).collect()),
        Fp5::Object(fields) => {
            Value::Object(fields.iter().map(|(k, v)| (k.clone(), fp5_to_value(v))).collect())
        }
    }
}

fn value_to_fp5(value: &Value) -> Result<Fp5, Failure> {
    match value {
        Value::Null => Ok(Fp5::Null),
        Value::Bool(b) => Ok(Fp5::Bool(*b)),
        Value::Int(n) => Ok(Fp5::Int(*n)),
        Value::Number(raw) => {
            Err((M6H_E_INVALID_ARGUMENT, format!("the research arguments contain a non-integer number `{raw}`")))
        }
        Value::String(s) => Ok(Fp5::Text(s.clone())),
        Value::Array(items) => items.iter().map(value_to_fp5).collect::<Result<Vec<_>, _>>().map(Fp5::List),
        Value::Object(fields) => {
            let mut out = BTreeMap::new();
            for (k, v) in fields {
                out.insert(k.clone(), value_to_fp5(v)?);
            }
            Ok(Fp5::Object(out))
        }
    }
}

fn answer_empty(answer: Option<&Fp5>) -> bool {
    match answer {
        None | Some(Fp5::Null) => true,
        Some(Fp5::List(items)) => items.is_empty(),
        Some(Fp5::Object(fields)) => {
            let mut lists = fields.values().filter_map(|value| match value {
                Fp5::List(items) => Some(items),
                _ => None,
            });
            let first = lists.next();
            first.is_some_and(|items| items.is_empty()) && lists.all(|items| items.is_empty())
        }
        Some(_) => false,
    }
}

fn read_json(read: &Read, session: &Session) -> Value {
    let (state_name, job, code, at, research_moved) = match &read.state {
        D2::Current => ("current", None, None, None, false),
        D2::Empty => ("empty", None, None, None, false),
        D2::Loading { job } => ("loading", *job, None, None, false),
        D2::Busy { code } => ("busy", None, Some(*code), None, false),
        D2::Stale { at, research_moved } => ("stale", None, None, at.as_ref(), *research_moved),
        D2::Error { code } => ("error", None, Some(*code), None, false),
    };
    json::object([
        ("version", Value::Int(RESULTS_VERSION)),
        ("status", Value::String(read.status.to_owned())),
        ("state", Value::String(state_name.to_owned())),
        ("job", job.map_or(Value::Null, |id| Value::Int(id as i64))),
        ("code", code.map_or(Value::Null, |c| Value::String(c.to_owned()))),
        ("at", at.map_or(Value::Null, Revision::to_json)),
        ("research_moved", Value::Bool(research_moved)),
        ("current_revision", session.layer.revision().to_json()),
        ("current_research", Value::String(session.research_digest.clone())),
        ("answer", read.answer.as_ref().map_or(Value::Null, fp5_to_value)),
    ])
}

/// Checks that `row` is one of the eleven built research rows; otherwise explains plainly why it is refused.
fn classify_row(session: &Session, row: &str) -> Result<(), Failure> {
    if ROWS.iter().any(|built| built.id == row) {
        return Ok(());
    }
    if row == "session.branch.select"
        || row.starts_with("research.")
        || row.starts_with("evidence.")
        || session.layer.table().row(row).is_none()
    {
        return Err((
            M6H_E_HOST,
            format!("{}: row `{row}` is not built in the research session", cmd_code::ROW_NOT_BUILT),
        ));
    }
    Err((
        M6H_E_HOST,
        format!("{GRANT_MISMATCH}: row `{row}` belongs to the solving session and is not served in the research session"),
    ))
}

// ----- the C interface

/// Opens a separate research session (`Profile::Research`) in `folder` (UTF-8, `folder_len` bytes). With `reopen` 0,
/// creates a new journal in a new or empty folder; with `reopen` 1, reopens an existing research session in `folder`,
/// restoring validated imports and listing recorded runs (marking missing, changed or invalid-provenance evidence as
/// `not_available`). Reopening a solving session's folder is refused with `LG3:capability.grant_mismatch`.
///
/// [`crate::m6h_answer`] gives `{"version", "revision", "research", "restored"}`. The solving session is untouched.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `folder` points to `folder_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_open(
    handle: *mut ShellHost,
    folder: *const u8,
    folder_len: usize,
    reopen: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let folder = Path::new(utf8(folder, folder_len, "research folder")?);
            let reopen = match reopen {
                0 => false,
                1 => true,
                other => return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a reopen flag of this interface"))),
            };
            if shell.research.session.is_some() {
                return Err((M6H_E_SESSION, "a research session is already open".to_owned()));
            }
            let loaded = shell.research.loaded(&shell.assets)?;
            let session = Session::open(loaded, folder, reopen)?;
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("revision", session.layer.revision().to_json()),
                ("research", Value::String(session.research_digest.clone())),
                ("restored", fp5_to_value(&session.restored)),
            ])
            .canonical();
            shell.research.session = Some(session);
            Ok(())
        })
    }
}

/// Closes the open research session, cancelling any running research job, waiting for its worker thread and releasing
/// its journal lock. The solving session is untouched.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_close(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let Some(mut session) = shell.research.session.take() else {
                return Err((M6H_E_SESSION, "no research session is open".to_owned()));
            };
            if let Some(in_flight) = &session.in_flight {
                let _ = session.cancel(in_flight.job);
            }
            drop(session);
            Ok(())
        })
    }
}

/// Grants the file at `path` (UTF-8) for reading under the logical archive name `name` (UTF-8) in the research
/// session's own file grant. Its bytes are captured now; earlier answers become stale. [`crate::m6h_answer`] gives
/// `{"version", "name", "sha256", "research"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `name` and `path` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_grant_read(
    handle: *mut ShellHost,
    name: *const u8,
    name_len: usize,
    path: *const u8,
    path_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let name = utf8(name, name_len, "grant name")?;
            let path = Path::new(utf8(path, path_len, "grant path")?);
            let session = shell.research.session_mut()?;
            let _ = session.pump();
            let grant = Grant::new()
                .read(name, path)
                .map_err(|error| (M6H_E_HOST, format!("the granted file `{name}` did not read: {error}")))?;
            let sha256 = grant.digest(name).unwrap_or_default().to_owned();
            session.add_grant(grant);
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("name", Value::String(name.to_owned())),
                ("sha256", Value::String(sha256)),
                ("research", Value::String(session.research_digest.clone())),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// Grants the file at `path` (UTF-8) for writing under the logical name `name` (UTF-8) in the research session's own
/// file grant. Nothing is written until an export row runs; earlier answers become stale. [`crate::m6h_answer`] gives
/// `{"version", "name", "research"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `name` and `path` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_grant_write(
    handle: *mut ShellHost,
    name: *const u8,
    name_len: usize,
    path: *const u8,
    path_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let name = utf8(name, name_len, "grant name")?;
            let path = Path::new(utf8(path, path_len, "grant path")?);
            let session = shell.research.session_mut()?;
            let _ = session.pump();
            session.add_grant(Grant::new().write(name, path));
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("name", Value::String(name.to_owned())),
                ("research", Value::String(session.research_digest.clone())),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// Reads the research panel's availability table ([`panel::palette`]) without starting a job. [`crate::m6h_answer`]
/// gives `{"version", "revision", "generation", "entries"}`, each entry `{"row", "available", "code"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_palette(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let session = shell.research.session_mut()?;
            let _ = session.pump();
            let availability = panel::palette(&session.layer);
            let computed = c600_command::Binding::Computed;
            let entries: Vec<Value> = ROWS
                .iter()
                .map(|row| row.id)
                .chain(H08_ROWS)
                .map(|id| match availability.answer(id, &computed) {
                    Some(Ok(())) => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(true)),
                        ("code", Value::Null),
                    ]),
                    Some(Err(code)) => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(false)),
                        ("code", Value::String(code.to_owned())),
                    ]),
                    None => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(false)),
                        ("code", Value::String(cmd_code::UNKNOWN_ROW.to_owned())),
                    ]),
                })
                .collect();
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("revision", availability.revision.to_json()),
                ("generation", Value::Int(availability.generation as i64)),
                ("entries", Value::Array(entries)),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// Invokes one of the eleven built research rows (`row`, UTF-8) with JSON object arguments `args` (UTF-8; null/empty
/// for `{}`) in the research session and schedules its job off the frame thread. Returns immediately without waiting
/// for the job. `*out_job` receives the research job ID (or 0 if refused by the layer). [`crate::m6h_answer`] gives
/// the layer's receipt JSON. Rows that are not built or belong to the solving session are refused with
/// [`M6H_E_HOST`] and a plain sentence.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` and `args` point to their readable bytes (`args` may
/// be null with length 0); `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_invoke(
    handle: *mut ShellHost,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let row = utf8(row, row_len, "research row")?;
            let args = match (args.is_null(), args_len) {
                (true, 0) => json::object([]),
                _ => json::parse(utf8(args, args_len, "research arguments")?.as_bytes())
                    .ok()
                    .filter(|value| value.as_object().is_some())
                    .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "the research arguments are no JSON object".to_owned()))?,
            };
            let session = shell.research.session_mut()?;
            let _ = session.pump();
            classify_row(session, row)?;
            let args_fp5 = value_to_fp5(&args)?;
            let receipt = panel::invoke(&mut session.shell, &mut session.layer, row, &args_fp5)
                .map_err(|error| (M6H_E_HOST, format!("{}: {}", error.code, error.detail)))?;
            session.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt.clone());
            if let Some(job_id) = receipt.job {
                session.by_job.insert(job_id, (receipt.command.clone(), receipt.request.clone(), row.to_owned()));
                out_job.write(job_id);
            }
            session.dispatch();
            shell.answer = receipt.to_json().canonical();
            Ok(())
        })
    }
}

/// Reads a research invocation's current D2 state and answer without blocking ([`panel::Host::read`]). Every completed
/// answer is bound to the command revision and research-data digest it was computed at; if either has changed, `state`
/// is `"stale"` (never `"current"`). [`crate::m6h_answer`] gives `{"version", "status", "state", "job", "code", "at",
/// "research_moved", "current_revision", "current_research", "answer"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `command` and `request` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_read(
    handle: *mut ShellHost,
    command: *const u8,
    command_len: usize,
    request: *const u8,
    request_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let command = utf8(command, command_len, "command ID")?;
            let request = utf8(request, request_len, "request digest")?;
            let session = shell.research.session_mut()?;
            let _ = session.pump();
            let Some(receipt) = session.receipts.get(&(command.to_owned(), request.to_owned())).cloned() else {
                return Err((
                    M6H_E_HOST,
                    format!(
                        "{}: the research session holds no receipt for `{command}`",
                        cmd_code::RESULT_GONE
                    ),
                ));
            };
            let read = session.read(&receipt);
            shell.answer = read_json(&read, session).canonical();
            Ok(())
        })
    }
}

/// Reads the research session's current state without blocking: whether it is open, its profile, revision, research
/// data digest, reopen restoration summary, live job count, and the last valid result recorded per row.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_status(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let Some(session) = shell.research.session.as_mut() else {
                shell.answer = json::object([
                    ("version", Value::Int(RESULTS_VERSION)),
                    ("open", Value::Bool(false)),
                    ("revision", Value::Null),
                    ("research", Value::Null),
                    ("restored", Value::Null),
                    ("live_jobs", Value::Int(0)),
                    ("last_valid", json::object([])),
                ])
                .canonical();
                return Ok(());
            };
            let _ = session.pump();
            let head = session.layer.revision();
            let current_research = session.research_digest.as_str();
            let mut last_valid = BTreeMap::new();
            for (row, snap) in &session.last_valid {
                let stale = snap.revision != *head || snap.research != current_research;
                last_valid.insert(
                    row.clone(),
                    json::object([
                        ("command", Value::String(snap.command.clone())),
                        ("request", Value::String(snap.request.clone())),
                        ("job", Value::Int(snap.job as i64)),
                        ("digest", Value::String(snap.digest.clone())),
                        ("revision", snap.revision.to_json()),
                        ("research", Value::String(snap.research.clone())),
                        ("stale", Value::Bool(stale)),
                    ]),
                );
            }
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("open", Value::Bool(true)),
                ("profile", Value::String("research".to_owned())),
                ("revision", head.to_json()),
                ("research", Value::String(session.research_digest.clone())),
                ("restored", fp5_to_value(&session.restored)),
                ("live_jobs", Value::Int(session.live_jobs().len() as i64)),
                ("last_valid", Value::Object(last_valid)),
            ])
            .canonical();
            Ok(())
        })
    }
}
