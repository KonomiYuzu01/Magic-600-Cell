//! The solver's own programs in a session (K2's package P6, flow 3; chapter 04 EV1.11, chapter 07 BND.22 to BND.29): a
//! `.6cs` program that the solver checked and activated in the editor runs here, and what it proposes reaches the puzzle
//! only as a preview that names its source and that the solver commits.
//!
//! - **Install** ([`m6h_set_program`]): the editor's library hands over the active version as JSON, since the libraries
//!   share no Rust object. The host checks the same bytes again in its own module set, under policy table version 1, and
//!   activates them only at the same closure digest. A program that its author class may not run is refused here with the
//!   module set's reason (OV-5).
//! - **Run** ([`run_jobs`]): the solver invokes the program's row; the host takes its job, binds the active version and
//!   runs it on a thread of its own, in the runtime's process (route RT1), never in this one. The engine side is
//!   `c600_tools::bridge::Bridge` on a reading copy of the session's layer, so a run holds nothing that could change the
//!   session, and the frame thread only looks whether the run has ended.
//! - **Proposal:** the run's boundary builds the block of a proposed word (module digest, entry, author, parts) and
//!   admits it; the host keeps the word with that block. A word that the entry returns without proposing it goes through
//!   the same boundary. The program itself previews, chooses and executes nothing.
//! - **End:** the row of a program that can give the solver a word is a workspace row ([`Programs::row_kind`]), so its
//!   completion writes the word with its block as the record [`record_name`], in the one durable action of the solver's command (ONE.52; the owner's reading of 18 November 2026:
//!   a run itself writes nothing). That record is then the shell's draft, which only the solver previews, with
//!   `operation.preview`'s key, and commits. The layer's provenance reader admits the block again, and the preview's
//!   source is OV-5's label of it.
//! - **Void:** a result holds only for the document, session, state, mode and profile that it was run on. A change of one
//!   before the preview voids it, with the reason in words. A run that fails, is refused or is cancelled leaves the last
//!   valid result, its record and the puzzle as they were.
//!
//! [`m6h_program_result`] answers the newest run and the last valid result, with its origin up to the commit.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use c600_check::{AuthorClass, Grant, Policy, PreviewRule};
use c600_command::layer::MODE;
use c600_command::receipt::Revision;
use c600_command::values::{BaseKey, Named, Stored};
use c600_command::{
    code, policy_name, Budget, CancelReason, CommandLayer, Error as LayerError, JobOutput, Kind, MemoryStore,
    PreviewState, Profile as SessionProfile, ProgramJob, Provenance, RecordValue, Secret, Shell, Status, Table,
    JOURNAL_ROW, POLICY_ROW,
};
use c600_digest::hex;
use c600_ir::{Effect, KernelOp, Puzzle as IrPuzzle, QTy, Ty};
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{Kernel, ProtectedSet, ProtectionMode, Snapshot};
use c600_module::code::{IDENTITY_MISMATCH, MODULE_NOT_CHECKED};
use c600_module::{
    verify, Binding, CheckReference, Entry, Files, Halt, HostPolicy, Identity, Modules, RunContext, FULL_MODEL_ID,
};
use c600_run::boundary::{Answer, Store as RunStore};
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::meter::code::{CANCELLED_BY_USER, NOT_GRANTED};
use c600_run::meter::Interruption;
use c600_run::provenance::{self, field, Author, Profile};
use c600_run::tower::{Handle, HandleTy};
use c600_run::value::Value;
use c600_runtime::parent::RUNTIME_LOST;
use c600_runtime::{BoundJob, Canceller, Config, Ended, JobOptions, Killer, Runtime};
use c600_tools::bridge::Bridge;
use c600_tools::kernel_rows;
use c600_tools::modules::{bind_job, ModuleRun};
use c600_tools::process::{stage_name, Cause};
use c600_tools::tool::{checker, contract};
use c600_tools::workspace::Reader;

use crate::turns::{row_id, Turns};
use crate::{intern, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT};

/// The version of this module's answers.
pub const PROGRAMS_VERSION: i64 = 1;
/// The wall-clock safety stop of one run (KN7.10); outside the deterministic key.
pub const RUN_DEADLINE: Duration = Duration::from_secs(60);
/// How long a cancelled run may take to stop by itself before its process is ended.
pub const CANCEL_GRACE: Duration = Duration::from_millis(500);
/// How often a cancel is repeated until the run takes it.
const CANCEL_STEP: Duration = Duration::from_millis(10);
/// The row a program's proposal names (KN5.9).
const PREVIEW_ROW: &str = "operation.preview";
/// The logical size of a Full state's handle, as the bridge declares it (DET.57).
const STATE_SIZE: u128 = c600_kernel::SLOTS as u128 * 4;

/// The workspace record that holds the newest word of the entry `entry` of module `module`, with its provenance block.
pub fn record_name(module: &str, entry: &str) -> String {
    format!("tool.{module}.{entry}")
}

/// What keeps a run's blocks and picks for the session's provenance reader, which finds a word's parts there (BND.24).
pub trait Keeper: Send {
    fn keep_run(&self, store: &RunStore);
}

impl Keeper for Reader {
    fn keep_run(&self, store: &RunStore) {
        Reader::keep_run(self, store);
    }
}

/// A program the solver activated, as the module set of this session holds it.
#[derive(Clone, Debug)]
struct Installed {
    module: String,
    entry: String,
    author: String,
    closure: String,
    source: String,
    /// Whether it can give the solver a word ([`gives_words`]).
    words: bool,
}

/// What a result was computed on; a change of any of these before the preview voids it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Basis {
    document: Option<String>,
    session: (String, u64),
    state: (u64, String),
    mode: String,
    profile: SessionProfile,
}

impl Basis {
    fn of(turns: &mut Turns) -> Result<Basis, String> {
        let document = turns.programs.document.clone();
        let layer = turns.layer()?;
        let revision = layer.revision();
        Ok(Basis {
            document,
            session: (revision.session.clone(), revision.epoch),
            state: (revision.state, revision.digest.clone()),
            mode: revision.mode.to_owned(),
            profile: layer.profile(),
        })
    }

    /// What of `now` is not what the run started on, in words.
    fn changed(&self, now: &Basis) -> Option<LayerError> {
        let what = if self.session != now.session {
            "session"
        } else if self.mode != now.mode || self.state != now.state {
            "state"
        } else if self.profile != now.profile {
            "profile"
        } else if self.document != now.document {
            "document"
        } else {
            return None;
        };
        let detail = format!("the {what} changed after the run started, so its result is void");
        Some(LayerError::new(code::REVISION_CHANGED, detail))
    }
}

/// A run in progress.
struct Flight {
    job: u64,
    command: String,
    request: String,
    program: Installed,
    basis: Basis,
    messages: Receiver<Message>,
    stop: Arc<Stop>,
}

impl Drop for Flight {
    /// A flight that is dropped before its run ended stops the run, without waiting for it.
    fn drop(&mut self) {
        self.stop.ask();
    }
}

/// What a run's thread tells the frame thread.
enum Message {
    /// A read of the session's journal, which the reading copy does not hold: the frame thread answers it.
    Journal {
        arg: Vec<u8>,
        ty: QTy,
        answer: Sender<Result<Value, &'static str>>,
    },
    End(Box<End>),
}

/// The end of a run, with the runtime for the next one.
struct End {
    runtime: Option<Runtime>,
    ran: Result<Ran, LayerError>,
}

/// What a run that ended with an output left.
struct Ran {
    output: String,
    /// The letters that the entry returned, if it returned a word.
    word: Option<Vec<i32>>,
    /// The word for the solver's draft and the digest of its block, when the boundary admitted it.
    offer: Option<(Vec<i32>, [u8; 32])>,
    /// Why a returned word is no draft: the boundary's refusal.
    withheld: Option<LayerError>,
    store: RunStore,
}

/// The newest run's status, for the panel.
struct Run {
    job: u64,
    row: String,
    status: &'static str,
    error: Option<LayerError>,
}

/// Where a result stands on its way to the puzzle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// A value, which reaches the puzzle by no way.
    Value,
    /// The word is the shell's draft.
    Draft,
    /// The solver previewed it.
    Preview,
    /// The solver committed the preview.
    Committed,
    /// Its basis changed before the preview.
    Void,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Value => "value",
            Stage::Draft => "draft",
            Stage::Preview => "preview",
            Stage::Committed => "committed",
            Stage::Void => "void",
        }
    }
}

/// The last valid result, with its origin.
struct Found {
    job: u64,
    program: Installed,
    basis: Basis,
    output: String,
    word: Option<Vec<i32>>,
    /// The record that holds the word, and the word's block as the record keeps it.
    record: Option<(String, RecordValue)>,
    stage: Stage,
    preview: Option<u64>,
    commit: Option<String>,
    /// Why the word is no draft, or why the result is void.
    why: Option<LayerError>,
}

/// A session's programs: the module set, the run in progress and the last results. The session holds it, so a session
/// switch drops it, and it may move to the key worker with the session.
pub struct Programs {
    modules: Modules,
    installed: BTreeMap<String, Installed>,
    /// The document in the editor, by its digest, as the panel told it last.
    document: Option<String>,
    /// The runtime's program (`c600-runtime`).
    runtime: Option<PathBuf>,
    /// The runtime of the last run, whose process serves the next one.
    idle: Option<Runtime>,
    flight: Option<Flight>,
    run: Option<Run>,
    result: Option<Found>,
    keeper: Option<Box<dyn Keeper>>,
}

impl Default for Programs {
    fn default() -> Programs {
        Programs {
            modules: Modules::new(Identity::full(), contract(), checker(), Grant::none())
                .with_policy(Some(HostPolicy::v1())),
            installed: BTreeMap::new(),
            document: None,
            runtime: None,
            idle: None,
            flight: None,
            run: None,
            result: None,
            keeper: None,
        }
    }
}

impl Programs {
    /// The programs of a session whose layer has `reader` as its provenance reader: a run's blocks go to it.
    pub fn over(reader: Option<&Reader>) -> Programs {
        let keeper = reader.map(|reader| Box::new(reader.clone()) as Box<dyn Keeper>);
        Programs { keeper, ..Programs::default() }
    }

    /// The kind of the row `row` when it registers: a workspace row for an installed program that can give the solver a
    /// word, whose completion keeps the word (ONE.52), and a query row, which changes nothing, for any other.
    pub(crate) fn row_kind(&self, row: &str) -> Kind {
        if self.installed.get(row).is_some_and(|program| program.words) {
            Kind::Workspace
        } else {
            Kind::Query
        }
    }

    /// Checks and activates the program of the editor's answer `bundle` ([`m6h_set_program`]). `registered` is the kind
    /// of its row when the session's table holds it: a row keeps its kind, so a query row takes no program with a word.
    fn install(&mut self, bundle: &Json, runtime: &str, registered: Option<Kind>) -> Result<Json, Failure> {
        let field = |key: &str| {
            let text = bundle.get(key).and_then(Json::as_str);
            text.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("the program has no `{key}`")))
        };
        let (module, function) = (field("module")?, field("entry")?);
        // An author the bundle does not name is unknown, never the solver.
        let author = bundle.get("author").and_then(Json::as_str).and_then(author).unwrap_or(Author::Unknown);
        let files = Files::new().with(field("file")?, field("text")?.as_bytes());
        let entry = Entry {
            module: module.to_owned(),
            function: function.to_owned(),
            author,
            profile: Profile::Solving,
            grant: Grant::none(),
            policy: Policy::interim(),
        };
        let refused = |refusal: c600_module::Refusal| (M6H_E_HOST, format!("{}: {}", refusal.code, refusal.detail));
        let candidate = self
            .modules
            .check(field("manifest")?.as_bytes(), field("lock")?.as_bytes(), &files, &[entry])
            .map_err(refused)?;
        let closure = hex(&candidate.digest);
        if closure != field("closure")? {
            let detail = "the program's text is not the version that the editor activated";
            return Err((M6H_E_HOST, format!("{MODULE_NOT_CHECKED}: {detail}")));
        }
        let row = row_id(module, function);
        let words = gives_words(field("manifest")?, field("lock")?, &files, function, author);
        if words && registered == Some(Kind::Query) {
            let detail = format!("`{row}` is registered as a row that keeps no word; give the entry another name");
            return Err((M6H_E_HOST, format!("{}: {detail}", code::OVERLAY_ROW_CONFLICT)));
        }
        let expected = self.modules.active(module);
        let activation = self
            .modules
            .activate_module(module, expected, candidate.digest, CheckReference(candidate.reference.0))
            .map_err(refused)?;
        let installed = Installed {
            module: module.to_owned(),
            entry: function.to_owned(),
            author: author.name().to_owned(),
            closure: closure.clone(),
            source: hex(&candidate.source),
            words,
        };
        self.installed.insert(row.clone(), installed);
        let runtime = (!runtime.is_empty()).then(|| PathBuf::from(runtime));
        if runtime != self.runtime {
            self.idle = None;
            self.runtime = runtime;
        }
        let previous = activation.previous.map_or(Json::Null, |digest| text(hex(&digest)));
        Ok(json::object([
            ("version", Json::Int(PROGRAMS_VERSION)),
            ("module", text(module)),
            ("entry", text(function)),
            ("row", text(row)),
            ("closure", text(closure)),
            ("previous", previous),
        ]))
    }

    /// The newest run and the last valid result, as [`m6h_program_result`] answers them.
    fn answer(&self) -> Json {
        let run = self.run.as_ref().map_or(Json::Null, |run| {
            let (code, detail) = words(run.error.as_ref());
            json::object([
                ("job", Json::Int(run.job as i64)),
                ("row", text(run.row.clone())),
                ("status", text(run.status)),
                ("code", code),
                ("detail", detail),
            ])
        });
        let result = self.result.as_ref().map_or(Json::Null, Found::answer);
        json::object([("version", Json::Int(PROGRAMS_VERSION)), ("run", run), ("result", result)])
    }
}

impl Found {
    fn answer(&self) -> Json {
        let (code, detail) = words(self.why.as_ref());
        let optional = |value: Option<String>| value.map_or(Json::Null, Json::String);
        let block = self.record.as_ref().map(|(_, value)| value.provenance.clone());
        let parts = block.as_deref().and_then(|block| provenance::read(block.as_bytes()).ok());
        let parts = parts.map(|block| field::parts(&block)).unwrap_or_default();
        json::object([
            ("job", Json::Int(self.job as i64)),
            ("module", text(self.program.module.clone())),
            ("entry", text(self.program.entry.clone())),
            ("author", text(self.program.author.clone())),
            ("profile", text(self.basis.profile.name())),
            ("closure", text(self.program.closure.clone())),
            ("source", text(self.program.source.clone())),
            ("document", optional(self.basis.document.clone())),
            ("word", self.word.as_deref().map_or(Json::Null, letters)),
            ("block", optional(block)),
            ("parts", Json::Array(parts.iter().map(|digest| text(hex(digest))).collect())),
            ("record", optional(self.record.as_ref().map(|(name, _)| name.clone()))),
            ("output", text(self.output.clone())),
            ("state", text(self.stage.name())),
            ("preview", self.preview.map_or(Json::Null, |id| Json::Int(id as i64))),
            ("commit", optional(self.commit.clone())),
            ("code", code),
            ("detail", detail),
        ])
    }
}

fn text(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

fn letters(word: &[i32]) -> Json {
    Json::Array(word.iter().map(|&letter| Json::Int(i64::from(letter))).collect())
}

fn words(error: Option<&LayerError>) -> (Json, Json) {
    error.map_or((Json::Null, Json::Null), |error| (text(error.code), text(error.detail.clone())))
}

/// Whether the checked program's entry can give the solver a word to preview: it returns or proposes one, and its author
/// class may prepare a preview (OV-5).
fn gives_words(manifest: &str, lock: &str, files: &Files, function: &str, author: Author) -> bool {
    let class = AuthorClass::from_name(author.name()).unwrap_or(AuthorClass::Unknown);
    if HostPolicy::v1().table().capability(class).preview == PreviewRule::Refused {
        return false;
    }
    let Ok(closure) = verify(manifest.as_bytes(), lock.as_bytes(), files, &Identity::full()) else { return false };
    let module = &closure.manifest.module;
    let functions = closure.program.modules.iter().filter(|m| m.name == *module).flat_map(|m| &m.functions);
    let returns = functions.filter(|f| f.name == function).any(|f| f.result.ty == Ty::Word);
    let report = c600_check::check(&closure.program);
    let effects = report.ok().and_then(|report| report.summary(module, function).map(|s| s.effects.clone()));
    returns || effects.is_some_and(|effects| effects.contains(&Effect::PreparePreview))
}

/// The author class that a bundle names (BND.18). A built-in tool is not the editor's to hand over.
fn author(name: &str) -> Option<Author> {
    [Author::Own, Author::ForkedBuiltIn, Author::Imported, Author::Unknown].into_iter().find(|a| a.name() == name)
}

impl Turns {
    /// Gives the session's layer `reader` as its provenance reader and the session's programs the same reader for their
    /// runs' blocks.
    pub fn set_tool_reader<R: Provenance + Keeper + Clone + 'static>(&mut self, reader: &R) -> Result<(), String> {
        self.layer()?.set_provenance(Box::new(reader.clone()));
        self.programs.keeper = Some(Box::new(reader.clone()));
        Ok(())
    }
}

/// Brings the session's programs up to date: takes the end of the run in progress, follows the last result to its
/// preview and commit or voids it, and starts the next waiting job of a program that is installed here. Another program
/// job stays for [`Turns::take_job`]. It never waits for a run.
pub(crate) fn run_jobs(turns: &mut Turns) -> Result<(), String> {
    if let Some(flight) = turns.programs.flight.take() {
        turns.programs.flight = follow(turns, flight)?;
    }
    track(turns)?;
    if turns.programs.flight.is_none() {
        start(turns)?;
    }
    Ok(())
}

/// Looks at the run `flight`, and gives it back while it goes on.
fn follow(turns: &mut Turns, flight: Flight) -> Result<Option<Flight>, String> {
    if !turns.live_jobs().iter().any(|job| job.job == flight.job) {
        // The layer ended the job (`job.stop`, a commit, an undo): dropping the flight stops the run, and its end counts
        // for nothing.
        let status = turns.layer()?.outcome(&flight.command, &flight.request).map(|receipt| receipt.status);
        let (status, error) = match status {
            Some(Status::Cancelled(CancelReason::ReplacedRevision)) => {
                let detail = "the state changed after the run started, so its result is void";
                ("void", Some(LayerError::new(code::REVISION_CHANGED, detail)))
            }
            _ => ("cancelled", None),
        };
        turns.programs.ended(&flight, status, error);
        return Ok(None);
    }
    loop {
        match flight.messages.try_recv() {
            Ok(Message::Journal { arg, ty, answer }) => {
                let _ = answer.send(kernel_rows::journal(turns.layer()?, &arg, &ty));
            }
            Ok(Message::End(end)) => {
                turns.programs.idle = end.runtime;
                finish(turns, flight, end.ran)?;
                return Ok(None);
            }
            Err(TryRecvError::Empty) => return Ok(Some(flight)),
            Err(TryRecvError::Disconnected) => {
                let lost = LayerError::new(RUNTIME_LOST, "the run's thread ended without a result");
                finish(turns, flight, Err(lost))?;
                return Ok(None);
            }
        }
    }
}

/// Reports the ended run to the layer. Its result counts only when the layer took it.
fn finish(turns: &mut Turns, flight: Flight, ran: Result<Ran, LayerError>) -> Result<(), String> {
    let stale = flight.basis.changed(&Basis::of(turns)?);
    let ran = match (stale, ran) {
        (Some(stale), _) => {
            turns.finish_job(flight.job, Err(stale.clone()));
            turns.programs.ended(&flight, "void", Some(stale));
            return Ok(());
        }
        (None, ran) => ran,
    };
    let ran = match ran {
        Ok(ran) => ran,
        Err(error) => {
            turns.finish_job(flight.job, Err(error.clone()));
            turns.programs.ended(&flight, "failed", Some(error));
            return Ok(());
        }
    };
    if let Some(keeper) = &turns.programs.keeper {
        keeper.keep_run(&ran.store);
    }
    let record = ran.offer.as_ref().and_then(|(word, digest)| {
        let block = String::from_utf8(ran.store.blocks.get(digest)?.clone()).ok()?;
        let name = record_name(&flight.program.module, &flight.program.entry);
        Some((name, RecordValue { payload: letters(word), provenance: block }))
    });
    let output =
        JobOutput { records: record.iter().cloned().collect(), ..JobOutput::of(Json::String(ran.output.clone())) };
    let receipt = turns.report(flight.job, Ok(output));
    if let Some(Status::Failed(error)) = receipt.map(|receipt| receipt.status) {
        turns.programs.ended(&flight, "failed", Some(error));
        return Ok(());
    }
    if let Some((name, _)) = &record {
        turns.set_draft(Some(draft(name)));
    }
    turns.programs.ended(&flight, "completed", None);
    turns.programs.result = Some(Found {
        job: flight.job,
        program: flight.program.clone(),
        basis: flight.basis.clone(),
        output: ran.output,
        word: ran.offer.map(|(word, _)| word).or(ran.word),
        stage: if record.is_some() { Stage::Draft } else { Stage::Value },
        record,
        preview: None,
        commit: None,
        why: ran.withheld,
    });
    Ok(())
}

/// The draft that names the record `name`.
fn draft(name: &str) -> Json {
    json::object([("record", text(name))])
}

impl Programs {
    fn ended(&mut self, flight: &Flight, status: &'static str, error: Option<LayerError>) {
        let row = row_id(&flight.program.module, &flight.program.entry);
        self.run = Some(Run { job: flight.job, row, status, error });
    }

    fn failed(&mut self, job: &ProgramJob, error: LayerError) {
        self.run = Some(Run { job: job.job, row: job.row.clone(), status: "failed", error: Some(error) });
    }
}

/// Follows the last result: from the draft to the preview that read its record and to that preview's commit. Before the
/// preview, a change of its basis or of its record voids it and takes its draft away.
fn track(turns: &mut Turns) -> Result<(), String> {
    let Some(mut result) = turns.programs.result.take() else { return Ok(()) };
    let now = Basis::of(turns)?;
    let layer = turns.layer()?;
    if let (Stage::Draft, Some((name, value))) = (result.stage, &result.record) {
        let named = draft(name);
        let reads = |p: &&c600_command::Preview| p.resolved.as_ref().is_some_and(|resolved| resolved.source == named);
        if let Some(preview) = layer.preview().filter(reads).filter(|_| layer.record(name) == Some(value)) {
            result.preview = Some(preview.id);
            result.stage = Stage::Preview;
        }
    }
    if let (Stage::Preview, Some(id)) = (result.stage, result.preview) {
        // A preview that the solver ended without a commit leaves the draft, which holds while its basis does.
        match layer.preview_state(id) {
            Some(PreviewState::Committed) => {
                // The head is the commit's event unless another step followed it in the same batch of keys.
                let revision = layer.revision();
                result.commit = (revision.state == result.basis.state.0 + 1).then(|| revision.head.clone());
                result.stage = Stage::Committed;
                turns.set_draft(None);
            }
            Some(PreviewState::Building | PreviewState::Ready | PreviewState::Presented) => {}
            _ => {
                result.preview = None;
                result.stage = Stage::Draft;
            }
        }
    }
    if matches!(result.stage, Stage::Draft | Stage::Value | Stage::Preview) {
        let layer = turns.layer()?;
        let kept = result.record.as_ref().is_none_or(|(name, value)| layer.record(name) == Some(value));
        let undone = || LayerError::new(code::REVISION_CHANGED, "the tool's word was undone or replaced");
        // The document may change once the solver was shown the preview, which names the version that ran.
        let seen = if result.stage == Stage::Preview { result.basis.document.clone() } else { now.document.clone() };
        let now = Basis { document: seen, ..now };
        if let Some(why) = result.basis.changed(&now).or_else(|| (!kept).then(undone)) {
            if result.record.is_some() {
                turns.set_draft(None);
            }
            result.why = Some(why);
            result.stage = Stage::Void;
        }
    }
    turns.programs.result = Some(result);
    Ok(())
}

/// Starts the waiting job of an installed program, if there is one.
fn start(turns: &mut Turns) -> Result<(), String> {
    let jobs = turns.live_jobs();
    let ours = |row: &Option<String>| row.as_ref().is_some_and(|row| turns.programs.installed.contains_key(row));
    let Some(waiting) = jobs.into_iter().find(|job| !job.running && ours(&job.row)) else { return Ok(()) };
    let Some(job) = turns.take_job() else { return Ok(()) };
    let started = launch(turns, &job, waiting.request);
    match started {
        Ok(flight) => {
            let row = job.row.clone();
            turns.programs.run = Some(Run { job: job.job, row, status: "running", error: None });
            turns.programs.flight = Some(flight);
        }
        Err(error) => {
            turns.finish_job(job.job, Err(error.clone()));
            turns.programs.failed(&job, error);
        }
    }
    Ok(())
}

/// Binds `job` to its module's active version and starts its thread.
fn launch(turns: &mut Turns, job: &ProgramJob, request: String) -> Result<Flight, LayerError> {
    let closed = |detail: String| LayerError::new(RUNTIME_LOST, detail);
    // The modules are checked for 600-cell-Full with Jumble off; a run never takes that identity in another session
    // (LG5.5, FREEZE-02).
    if job.revision.identity != FULL_MODEL_ID || job.revision.mode != MODE {
        let detail = format!(
            "the session is model `{}` in mode `{}`, and a tool of the editor runs only for 600-cell-Full with Jumble \
             off (LG5.5, KN1.4)",
            job.revision.identity, job.revision.mode
        );
        return Err(LayerError::new(IDENTITY_MISMATCH, detail));
    }
    let program = turns.programs.installed.get(&job.row).cloned();
    let program = program.ok_or_else(|| LayerError::new(MODULE_NOT_CHECKED, "the row's program is not installed"))?;
    let binding = bind_job(&turns.programs.modules, job)?;
    let path = turns.programs.runtime.clone().ok_or_else(|| closed("no runtime is loaded".to_owned()))?;
    let runtime = turns.programs.idle.take().unwrap_or_else(|| Runtime::new(Config::new(path)));
    let basis = Basis::of(turns).map_err(closed)?;
    let layer = turns.layer().map_err(closed)?;
    let copy = Copied {
        kernel: layer.kernel().clone(),
        revision: layer.revision().clone(),
        state: layer.snapshot().clone(),
        witnessed: layer.full_head_witnessed(),
        protected: layer.protected().clone(),
        policy: layer.policy(),
    };
    let run = ModuleRun::of_job(job, Vec::new(), Identity::full());
    let (outbox, messages) = mpsc::channel();
    let stop = Arc::new(Stop::default());
    let (halt, budget) = (stop.clone(), job.budget);
    let work = move || {
        let mut runtime = runtime;
        let ran =
            catch_unwind(AssertUnwindSafe(|| execute(&binding, &run, budget, &copy, &mut runtime, &halt, &outbox)))
                .unwrap_or_else(|_| Err(LayerError::new(RUNTIME_LOST, "the run panicked")));
        halt.lock().ended = true;
        let _ = outbox.send(Message::End(Box::new(End { runtime: Some(runtime), ran })));
    };
    thread::Builder::new()
        .name("c600 program run".to_owned())
        .spawn(work)
        .map_err(|error| closed(format!("the run's thread did not start: {error}")))?;
    Ok(Flight { job: job.job, command: job.command.clone(), request, program, basis, messages, stop })
}

/// How a run is stopped from outside its thread.
#[derive(Default)]
struct Stop(Mutex<Stopping>);

#[derive(Default)]
struct Stopping {
    asked: bool,
    ended: bool,
    handles: Option<(Canceller, Killer)>,
}

impl Stop {
    fn lock(&self) -> MutexGuard<'_, Stopping> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Interrupts the run (KN7.9), and ends its process when it has not stopped after [`CANCEL_GRACE`]. A thread of its
    /// own does both, so the caller never waits. The kill happens under the lock, before the run can end and hand its
    /// runtime on.
    fn ask(self: &Arc<Stop>) {
        let mut held = self.lock();
        if held.ended || std::mem::replace(&mut held.asked, true) {
            return;
        }
        drop(held);
        let stop = self.clone();
        let work = move || {
            let mut waited = Duration::ZERO;
            loop {
                let held = stop.lock();
                if held.ended {
                    return;
                }
                if let Some((canceller, killer)) = &held.handles {
                    if waited >= CANCEL_GRACE {
                        return killer.kill();
                    }
                    canceller.cancel(Interruption::ByUser);
                    waited += CANCEL_STEP;
                }
                drop(held);
                thread::sleep(CANCEL_STEP);
            }
        };
        // Without a thread, the run's deadline ends it.
        let _ = thread::Builder::new().name("c600 program stop".to_owned()).spawn(work);
    }
}

/// What a run reads of the session, copied when it starts.
struct Copied {
    kernel: Arc<Kernel>,
    revision: Revision,
    state: Snapshot,
    witnessed: bool,
    protected: ProtectedSet,
    policy: ProtectionMode,
}

impl Copied {
    /// A layer of its own at the copied state, protection and policy, with nothing of the session's store.
    fn layer(&self) -> Result<CommandLayer, LayerError> {
        let secret = [0; 32];
        let mut layer = CommandLayer::new(
            self.kernel.clone(),
            Table::h08(),
            Secret::fixed(secret),
            MemoryStore::default(),
            &self.revision.session,
            self.state.clone(),
            self.protected.clone(),
        );
        if self.policy != ProtectionMode::Net {
            let args = json::object([("confirm", Json::Bool(true)), ("policy", text(policy_name(self.policy)))]);
            Shell::new(Secret::fixed(secret), "copy").invoke(&mut layer, POLICY_ROW, args)?;
            if layer.policy() != self.policy {
                return Err(LayerError::new(
                    RUNTIME_LOST,
                    "the run's copy of the session has another protection policy",
                ));
            }
        }
        Ok(layer)
    }
}

/// The run's engine side: the bridge on the reading copy, except for what the copy cannot answer. A proposal goes no
/// further than here: its word and block wait in the run's boundary for the frame thread.
struct Desk<'a> {
    bridge: Bridge<'a>,
    copied: &'a Copied,
    frame: &'a Sender<Message>,
    proposed: bool,
}

impl Host for Desk<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        self.bridge.tariff(request)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::Propose { target, .. } if *target != PREVIEW_ROW => Err(NOT_GRANTED),
            // One draft holds one word: the first proposal stands, as the layer keeps its first preview (KN5.12).
            Request::Propose { .. } if self.proposed => Err(code::LANE_FULL),
            Request::Propose { .. } => {
                self.proposed = true;
                Ok(Value::receipt(vec![("status", Value::tag("accepted"))]))
            }
            Request::SnapshotWith { query, arg, ty } if *query == JOURNAL_ROW => {
                let (answer, answered) = mpsc::channel();
                let read = Message::Journal { arg: arg.to_vec(), ty: (*ty).clone(), answer };
                let lost = |_| RUNTIME_LOST;
                self.frame.send(read).map_err(|_| RUNTIME_LOST)?;
                answered.recv().map_err(lost)?
            }
            // The session's own revision names the state, not the copy's.
            Request::Kernel { op: KernelOp::Snapshot(IrPuzzle::Full), args: [], .. } => {
                let Revision { session, head, digest, .. } = self.copied.revision.clone();
                let key = BaseKey::Revision { session, head, digest };
                let root = Stored::Full { state: self.copied.state.clone(), witnessed: self.copied.witnessed };
                let values = self.bridge.values();
                values.insert_root(key.clone(), Arc::new(root));
                let id = values.handle(Named::Root(key))?;
                Ok(Value::handle(Handle::new(HandleTy::State(IrPuzzle::Full), id, STATE_SIZE)))
            }
            _ => self.bridge.perform(request),
        }
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8]) -> Result<(), &'static str> {
        self.bridge.sink(sink, value, bytes)
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        self.bridge.declared(request)
    }
}

/// Runs the bound entry in the runtime's process, on the run's own thread.
fn execute(
    binding: &Binding,
    run: &ModuleRun,
    budget: Budget,
    copied: &Copied,
    runtime: &mut Runtime,
    stop: &Stop,
    frame: &Sender<Message>,
) -> Result<Ran, LayerError> {
    let mut layer = copied.layer()?;
    let bridge = Bridge::new(&mut layer, &run.run).with_budget(budget);
    let mut desk = Desk { bridge, copied, frame, proposed: false };
    let mut store = RunStore::default();
    runtime.start().map_err(|fault| stopped(Cause::Lost(fault)))?;
    {
        let mut held = stop.lock();
        if held.asked {
            return Err(LayerError::new(CANCELLED_BY_USER, "the run was cancelled"));
        }
        held.handles = runtime.canceller().zip(runtime.killer());
    }
    let options = JobOptions { record: false, menu: run.menu.clone(), ..JobOptions::new(run.limits) };
    let job = BoundJob::new(binding, run.args.clone(), options).map_err(|refused| stopped(Cause::Refused(refused)))?;
    let context = RunContext {
        session: &run.session,
        menu: run.menu.as_ref(),
        run: &run.run,
        base: &run.base,
        inputs: run.inputs.clone(),
        pins: binding.pins(),
    };
    let ended = binding.run_with(context, &mut desk, &mut store, |host| {
        let ran = match runtime.run_bound(&job, host, Some(RUN_DEADLINE)) {
            Ok(Ended::Ran(run)) => run,
            Ok(Ended::Refused(refused)) => return Err(Cause::Refused(refused)),
            Err(fault) => return Err(Cause::Lost(fault)),
        };
        // A returned word gets its block, and the policy's answer, from the boundary that a proposed one gets it from.
        if let (Some(_), Some(Value::Word(word))) = (&ran.output, &ran.value) {
            let _ = host.perform(&Request::Propose { word, target: PREVIEW_ROW, request: &[] });
        }
        Ok(ran)
    });
    let bound = ended.map_err(|halt| match halt {
        Halt::Refused(refusal) => LayerError::new(refusal.code, refusal.detail),
        Halt::Executor(halted) => stopped(halted.cause),
    })?;
    let (ran, shown) = (bound.outcome.run, bound.outcome.shell);
    let Some(output) = ran.output else {
        let code = ran.summary.code.unwrap_or(RUNTIME_LOST);
        return Err(LayerError::new(code, format!("the run ended {:?} with no output", ran.summary.outcome)));
    };
    let approval = binding.approval();
    let class = approval.entry.author;
    if matches!(class, Author::Imported | Author::Unknown) && approval.admitted.separation.reads_state {
        let detail = format!(
            "a tool of class `{}` that read the state publishes nothing in a solving session (OV-5)",
            class.name()
        );
        return Err(LayerError::new(NOT_GRANTED, detail));
    }
    let word = match &ran.value {
        Some(Value::Word(letters)) => Some(letters.to_vec()),
        _ => None,
    };
    let offer = shown.iter().find(|shown| matches!(shown.answer, Answer::Previewed(_)));
    let offer = offer.map(|shown| (shown.word.clone(), shown.block));
    let refusal = shown.iter().find_map(|shown| match &shown.answer {
        Answer::Refused(refusal) => Some((shown, LayerError::new(refusal.code, refusal.detail.clone()))),
        Answer::Previewed(_) => None,
    });
    let withheld = match (&offer, refusal) {
        (None, Some((shown, error))) if word.as_ref() == Some(&shown.word) => Some(error),
        // The program proposed a word and the boundary refused it: that is the run's end, with the reason.
        (None, Some((_, error))) => return Err(error),
        _ => None,
    };
    Ok(Ran { output: String::from_utf8_lossy(&output).into_owned(), word, offer, withheld, store })
}

/// The error of a run that left no interpreter run.
fn stopped(cause: Cause) -> LayerError {
    match cause {
        Cause::Refused(refused) => {
            let code = refused.codes.first().and_then(|code| intern(code).ok()).unwrap_or(RUNTIME_LOST);
            LayerError::new(code, format!("refused at the {} stage: {}", stage_name(refused.stage), refused.detail))
        }
        Cause::Lost(fault) => LayerError::new(fault.code(), fault.detail),
        Cause::OtherSource => LayerError::new(RUNTIME_LOST, "the runtime was handed another source"),
    }
}

/// Installs a program that the editor's library activated: `program` (UTF-8 JSON, `program_len` bytes) is the `program`
/// of `m6e_activate`'s answer, `{"module", "entry", "author", "closure", "source", "file", "manifest", "lock", "text"}`.
/// The host checks the text again under policy table version 1 for its author class (a missing or other class counts as
/// `unknown`) and makes it the module's active version when its closure digest is the editor's; a refusal answers
/// [`M6H_E_HOST`] with the host's code and reason and changes nothing, and so does a program with a word for a row that
/// registered as a query row ([`crate::m6h_register_row`] after this call makes it a workspace row). `runtime` (UTF-8, `runtime_len` bytes; the host's
/// `c600-runtime` binary) is the program that later runs start; an empty one leaves them without a runtime, and
/// each then fails, since no run runs in this process. [`crate::m6h_answer`] gives `{"version", "module", "entry", "row",
/// "closure", "previous"}`. The session holds its programs: a new session starts with none.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `program` points to its readable bytes; `runtime` is null
/// with length 0 or points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_set_program(
    handle: *mut ShellHost,
    program: *const u8,
    program_len: usize,
    runtime: *const u8,
    runtime_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let bundle = json::parse(utf8(program, program_len, "program")?.as_bytes());
            let bundle = bundle.map_err(|_| (M6H_E_INVALID_ARGUMENT, "the program is not JSON".to_owned()))?;
            let runtime = if runtime_len == 0 { "" } else { utf8(runtime, runtime_len, "runtime program path")? };
            let turns = shell.turns()?;
            let named = |key: &str| bundle.get(key).and_then(Json::as_str).unwrap_or_default();
            let row = row_id(named("module"), named("entry"));
            let layer = turns.layer().map_err(|e| (M6H_E_HOST, e))?;
            let registered = layer.table().row(&row).map(|row| row.kind);
            shell.answer = shell.turns()?.programs.install(&bundle, runtime, registered)?.canonical();
            Ok(())
        })
    }
}

/// Tells the session which document the editor shows, by its digest (`digest`, UTF-8, `digest_len` bytes; the `digest`
/// of `m6e_set_text`'s answer). A result of another document that the solver did not preview yet is void from then on.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `digest` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_program_text(handle: *mut ShellHost, digest: *const u8, digest_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let digest = utf8(digest, digest_len, "document digest")?.to_owned();
            let turns = shell.turns()?;
            turns.programs.document = Some(digest);
            track(turns).map_err(|e| (M6H_E_HOST, e))
        })
    }
}

/// The newest run of a program and the last valid result, `{"version", "run", "result"}`, each null before the first.
///
/// - `run` is `{"job", "row", "status", "code", "detail"}`: `running`, `completed`, `failed`, `cancelled` or `void` (the
///   document, state, mode, profile or session changed while it ran), with the code and reason of a failed or void one.
/// - `result` is `{"job", "module", "entry", "author", "profile", "closure", "source", "document", "word", "block",
///   "parts", "record", "output", "state", "preview", "commit", "code", "detail"}`: the program and the digests of the
///   version that ran, the word's provenance block and its parts' digests, the record that keeps both, and how far the
///   word came. `state` is `value` (no word for the puzzle), `draft`, `preview` (with the preview's ID), `committed`
///   (with the commit's event) or `void`; `code` and `detail` say why a word is no draft or why the result is void.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_program_result(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.answer = shell.turns()?.programs.answer().canonical();
            Ok(())
        })
    }
}
