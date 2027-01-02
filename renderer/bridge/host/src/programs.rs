//! The solver's own programs in a session (K2's package P6, flow 3; chapter 04 EV1.11, chapter 07 BND.22 to BND.29): a
//! `.6cs` program that the solver checked and activated in the editor runs here, and what it proposes reaches the puzzle
//! only as a preview that names its source and that the solver commits.
//!
//! - **Document** ([`m6h_program_text`]): the host keeps how the editor's text came, as the route that brought it says:
//!   typed, imported, forked with its lineage, or opened with a script of the session. The author class follows from that
//!   and only gets less trusted until the document is emptied or another script is opened. It outlives a session switch, and
//!   the class of a text that was saved, kept with the session or run outlives the program ([`texts`]).
//! - **Install** ([`m6h_set_program`]): the editor's library hands over the active version as JSON, since the libraries
//!   share no Rust object. The host checks the same bytes again in its own module set, under policy table version 1, for
//!   the document's class and the module's own exported commands, and activates them only at the same closure digest. A
//!   bundle that says something else, and a program that its class may not run, are refused here with the reason (OV-5). So is
//!   one with a text that the solver may not have written, without their consent for it ([`crate::overlay::Permits`]).
//! - **Run** ([`run_jobs`]): the solver invokes the program's row; the host takes its job, binds the active version and
//!   runs it on a thread of its own, in the runtime's process (route RT1), never in this one. The engine side is
//!   `c600_tools::bridge::Bridge` on a reading copy of the session's layer, so a run holds nothing that could change the
//!   session, and the frame thread only looks whether the run has ended. The host owns every such thread ([`Bench`]), and
//!   no frame waits for one.
//! - **Proposal:** the run's boundary builds the block of a proposed word (module digest, entry, author, parts) and
//!   admits it. A word that the entry returns without proposing it goes through the same boundary. The program itself
//!   chooses and executes nothing.
//! - **End:** the word becomes the pending preview, with its block, inside the command that started the run (ADR-D01.58),
//!   when the layer takes it (`CommandLayer::finish_run`). A long word is computed on the worker of the solver's own long
//!   words ([`crate::computing`]), and the run goes on until its preview is there or is none, so that it ends once. A run
//!   changes nothing of the session: no record, no draft, no action in a history; a program's row is a query row. The
//!   solver commits the preview or ends it.
//! - **Handed out:** the panel shows a run's output, also when its word is withheld or is one of several in a value. The
//!   layer remembers each such word by its digest, with its block, beside the journal (`CommandLayer::run_handed_out`), so
//!   a solver may type it, and it is the script's then too. That file decides nothing else, as the notes there.
//! - **Changes of the shell** ([`customisation`]): a program that publishes changes instead of a word stages them. They
//!   reach the overlay as one proposal ([`crate::overlay::completed`]), which the solver previews and applies.
//! - **Drawing** ([`crate::own_views`]): a program that publishes one view record draws it, returns nothing and proposes
//!   nothing. The run's thread builds the drawing, so the run goes on until that is done.
//! - **Inputs** ([`inputs`]): an entry whose parameters are named for pieces, places and orbits waits for the solver's clicks
//!   before it runs, and its last inputs are kept for the key that runs it again.
//! - **Void:** a run counts only for the session, mode, state, protection and profile that it started on, and for the text
//!   that its own script had then. A change of one while it runs voids it, with the reason in words, also when the solver
//!   takes the change back, and so does the closing of its script. Another script may be opened, shown and changed
//!   ([`texts::Changes`]). A run that fails, is void or is cancelled leaves the last valid result and the puzzle as they were.
//!
//! [`m6h_program_result`] answers the newest run and the last valid result, with its origin up to the commit, and
//! [`m6h_program_ends`] how each of the last runs ended and what it left ([`ends`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use c600_check::{Grant, Policy, Row};
use c600_command::customisation::FilterAsk;
use c600_command::layer::locks::Locks;
use c600_command::layer::roles::{ChoiceRevision, Choices};
use c600_command::layer::{run_is_stale, JUMBLE_ON_MODE, MODE};
use c600_command::macros::literal_digest;
use c600_command::receipt::Revision;
use c600_command::values::{BaseKey, Named, Stored};
use c600_command::{
    code, Alphabet, Budget, CancelReason, CommandLayer, Error as LayerError, HistoryPosition, JobOutput, Position,
    PreviewState, Profile as SessionProfile, ProgramJob, Receipt, RunWord, Status, Table, JOURNAL_ROW,
};
use c600_digest::{hex, sha256_hex};
use c600_ir::{Effect, Expr, FnKind, KernelOp, Prim, Puzzle as IrPuzzle, QTy, Ty};
use c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON;
use c600_jumble::levels::Derived as JumbleDerived;
use c600_jumble::Context as Exact;
use c600_jumble_tool::locality;
use c600_jumble_tool::rows::Rows as JumbleRows;
use c600_jumble_tool::word::Alphabet as JumbleAlphabet;
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{IdentityBlock, Kernel, Puzzle as KernelPuzzle, Snapshot};
use c600_module::code::{IDENTITY_MISMATCH, MODULE_NOT_CHECKED};
use c600_module::fork::{Script, Stands, Used};
use c600_module::{
    resolve, verify, Binding, CheckReference, Entry, Files, Halt, HostPolicy, Identity, Manifest, ModuleSets, RunContext,
    FULL_MODEL_ID,
};
use c600_overlay::{Came, Record};
use c600_run::boundary::{Answer, Store as RunStore};
use c600_run::interp::{Host, Limit, Request, RowTariff, Sink};
use c600_run::meter::code::{CANCELLED_BY_USER, NOT_GRANTED};
use c600_run::meter::Interruption;
use c600_run::provenance::{self, field, Author, Profile};
use c600_run::tower::{Handle, HandleTy};
use c600_run::trace::KEY_CONTRACT_MISMATCH;
use c600_run::value::Value;
use c600_runtime::parent::RUNTIME_LOST;
use c600_runtime::{BoundJob, Canceller, Config, Ended, Fault, Halter, JobOptions, Runtime};
use c600_session::documents::Modules;
use c600_tools::bridge::Bridge;
use c600_tools::kernel_rows::{self, SetupTable};
use c600_tools::modules::{bind_job, ModuleRun};
use c600_tools::process::{stage_name, Cause};
use c600_tools::supports::full_relation;
use c600_tools::tool::{checker, contract};
use c600_tools::workspace::Reader;

use crate::own_views::{is_drawing, Drawn, Easel, Maker, OwnViews, Pad, Part};
use crate::services::{script_named, script_with};
use crate::turns::{row_id, Turns};
use crate::{evidence, intern, overlay, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT};

mod customisation;
mod ends;
pub(crate) mod inputs;
mod lines;
mod texts;
mod why;

use crate::overlay::Asked;
use customisation::Collector;
use ends::{End as RunEnd, Ends, Left};
use inputs::{Filled, Inputs, Taken, Want};
use lines::Lines;
use texts::{Changes, Document, Texts};
use why::{Met, Watched};

/// The version of this module's answers.
pub const PROGRAMS_VERSION: i64 = 1;
/// The wall-clock safety stop of one run (KN7.10); outside the deterministic key.
pub const RUN_DEADLINE: Duration = Duration::from_secs(60);
/// How long a cancelled run may take to stop by itself before its process is ended.
pub const CANCEL_GRACE: Duration = Duration::from_millis(500);
/// How often a cancel is repeated until the run takes it.
const CANCEL_STEP: Duration = Duration::from_millis(10);
/// How long a run waits for the unsaved texts to be written first: no disk keeps the solver from running a script.
const TEXTS_FIRST: Duration = Duration::from_secs(1);
/// The row a program's proposal names (KN5.9).
pub(crate) const PREVIEW_ROW: &str = "operation.preview";
/// The rows served only for 600-cell-Full with Jumble off; reading one on a jumbled solve stops with
/// `KN5:input.retained_tool_needs_jumble_off`.
const FULL_ONLY_ROWS: [&str; 9] = [
    kernel_rows::POSITIONS,
    kernel_rows::LABELS,
    kernel_rows::EFFECT,
    kernel_rows::SETUPS,
    kernel_rows::STRUCTURE_COMPARE,
    kernel_rows::FILTER_PREVIEW,
    kernel_rows::STRUCTURE_LAYER,
    kernel_rows::ORBITS_ROW,
    kernel_rows::CHOICES,
];
/// Plain-English refusal when a script on a jumbled solve attempts an action beyond observing or drawing.
const JUMBLE_OBSERVE_ONLY: &str =
    "a script on a jumbled solve can only observe or draw a view; it cannot prepare a preview, return a word, stage \
     shell changes, or write a draft or record";

/// Why a run that a control started leaves nothing: it did more than read.
const CONTROL_ONLY_READS: &str =
    "a control runs a script that only reads, and this one did more: its own key or button runs it";

/// The logical size of a Full state's handle, as the bridge declares it (DET.57).
const STATE_SIZE: u128 = c600_kernel::SLOTS as u128 * 4;

fn module_identity(block: &IdentityBlock) -> Result<Identity, LayerError> {
    let opt = |v: &Option<String>| v.as_deref().map_or(provenance::Json::Null, provenance::Json::text);
    let puzzle = match block.puzzle {
        KernelPuzzle::Full => "full",
        KernelPuzzle::Jumbling => "jumbling",
    };
    let json = provenance::Json::object([
        ("contract_rev", opt(&block.contract_rev)),
        ("menu_id", opt(&block.menu_id)),
        ("menu_order", opt(&block.menu_order)),
        ("model_id", provenance::Json::text(&block.model_id)),
        ("puzzle", provenance::Json::text(puzzle)),
    ]);
    Identity::from_json(&json).map_err(|r| LayerError::new(r.code, r.detail))
}

fn identity_json(identity: &Identity) -> Json {
    json::parse(&provenance::canonical(identity.json())).expect("canonical identity JSON")
}

fn puzzle_name(identity: &Identity) -> &'static str {
    match identity.json().get("puzzle").and_then(|v| v.as_text()) {
        Some("jumbling") => "jumbling",
        _ => "full",
    }
}

/// The open session's host-owned check identity and profile, without cloning poses.
pub(crate) fn session_context(turns: &Turns) -> Result<(Identity, Profile), LayerError> {
    let session = turns.session().ok_or_else(|| LayerError::new(RUNTIME_LOST, "the session is closed"))?;
    let identity = match session.layer.jumbled() {
        Some(jumbled) => module_identity(jumbled.identity())?,
        None => Identity::full(),
    };
    let profile = match session.layer.profile() {
        SessionProfile::Solving => Profile::Solving,
        SessionProfile::ToolAuthoring => Profile::ToolAuthoring,
        SessionProfile::Research => Profile::Research,
    };
    Ok((identity, profile))
}

impl ShellHost {
    /// The open script that the editor shows, as far as the host can tell it, for a test.
    #[doc(hidden)]
    pub fn script_shown(&self) -> Option<String> {
        self.bench.lock().document.script.clone()
    }
}

/// What outlives a session: the editor's document, what the host knows of texts, and the threads of the programs' runs.
/// The host holds one and gives it to each session's [`Programs`]; the last hold on it, or [`Bench::close`], ends what
/// still runs and joins it.
#[derive(Clone, Default)]
pub(crate) struct Bench(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    document: Document,
    /// The changes of the open scripts; a run keeps those of its start.
    changes: Arc<Changes>,
    /// The texts of the solver's own solves.
    account: Texts,
    /// The texts of the open session, when it is a measured run or a practice copy.
    own: Option<Texts>,
    workers: Vec<Worker>,
    /// How many sessions the host began: the token of the open one, by which the panel knows a new session.
    sessions: u64,
    /// The solver's copies in the place of shipped modules, and the versions of the library that may be used, as the overlay
    /// has them.
    stands: Arc<Stands>,
    /// Which texts of other authors may run.
    permits: Arc<overlay::Permits>,
    lines: Lines,
    setups: Arc<Setups>,
}

/// The certified setup table of the open program, for the runs that read it.
#[derive(Default)]
struct Setups {
    /// The folder of the model's files.
    assets: PathBuf,
    table: Mutex<Option<Arc<SetupTable>>>,
}

impl Setups {
    /// The table, which the first run that reads it loads on its own thread. One that does not load is tried again by the
    /// next such run.
    fn table(&self) -> Result<Arc<SetupTable>, String> {
        let mut table = self.table.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(table) = &*table {
            return Ok(table.clone());
        }
        let loaded = Arc::new(SetupTable::load(&self.assets)?);
        Ok(table.insert(loaded).clone())
    }
}

/// A thread that a session's programs started. Its drop joins it, so none is ever let go.
struct Worker {
    /// How the run on the thread is stopped; `None` for a thread that only ends a runtime.
    stop: Option<Arc<Stop>>,
    /// There until the drop.
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// Whether its threads have returned. A thread that has returned still leaves the process, which takes long on a busy
    /// machine (hundreds of milliseconds were measured), so no frame joins one.
    fn finished(&self) -> bool {
        let returned = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        returned && self.stop.as_ref().is_none_or(|stop| stop.finished())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // The run has ended, so no stop starts a thread any more.
        if let Some(canceller) = self.stop.take().and_then(|stop| stop.lock().thread.take()) {
            let _ = canceller.join();
        }
    }
}

/// Where the texts of a session are looked up and written down.
pub(crate) enum Whose {
    /// With the account: a solve of the solver's own.
    Account,
    /// In its own folder: a measured run.
    Run,
    /// In the record of its own folder, which the worker that replayed it has read: a practice copy. Without a record
    /// nothing tells whose its texts are, but for what is typed in this run of the program.
    Copy(Option<Record>),
}

impl Bench {
    /// The bench of a host whose model is in the folder `assets`.
    pub(crate) fn of(assets: &Path) -> Bench {
        let bench = Bench::default();
        bench.lock().setups = Arc::new(Setups { assets: assets.to_owned(), ..Setups::default() });
        bench
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes over what the overlay has in the place of shipped modules, at each change.
    pub(crate) fn stand(&self, stands: impl Into<Arc<Stands>>, permits: overlay::Permits) {
        let mut held = self.lock();
        (held.stands, held.permits) = (stands.into(), Arc::new(permits));
        held.end_again();
        held.settle();
    }

    pub(crate) fn permits(&self) -> Arc<overlay::Permits> {
        self.lock().permits.clone()
    }

    pub(crate) fn stands(&self) -> Arc<Stands> {
        self.lock().stands.clone()
    }

    /// The same for the compile of a script on the documents' thread, which asks at that moment. It does not keep the host.
    pub(crate) fn modules(&self) -> Modules {
        let held = Arc::downgrade(&self.0);
        Arc::new(move || held.upgrade().map_or_else(Arc::default, |held| Bench(held).stands()))
    }

    fn hold(&self, stop: Option<Arc<Stop>>, thread: JoinHandle<()>) {
        self.lock().workers.push(Worker { stop, thread: Some(thread) });
    }

    /// Ends `runtime` on a thread of its own: the end of its process is waited for there.
    fn retire(&self, runtime: Runtime) {
        // Without a thread it ends here.
        if let Ok(thread) = thread::Builder::new().name("c600 runtime end".to_owned()).spawn(move || drop(runtime)) {
            self.hold(None, thread);
        }
    }

    /// Gives away the workers whose threads have returned: the thread of the next run joins them.
    fn past(&self) -> Vec<Worker> {
        let mut held = self.lock();
        let (past, running) = held.workers.drain(..).partition(Worker::finished);
        held.workers = running;
        past
    }

    /// Ends every run at once, writes what the records of texts still have to say and joins every thread: none of this
    /// library's code runs for a program afterwards. For the host's end only, since it waits.
    pub(crate) fn close(&self) {
        let mut held = self.lock();
        let workers = std::mem::take(&mut held.workers);
        let texts = [Some(std::mem::take(&mut held.account)), held.own.take()];
        drop(held);
        let records: Vec<_> = texts.into_iter().flatten().filter_map(Texts::end).collect();
        end(workers);
        for record in records {
            let _ = record.join();
        }
    }

    /// A session begins; its token. `own` are its texts when it is a measured run or a practice copy, where they are apart
    /// from the solver's.
    fn begin(&self, own: Option<Texts>) -> u64 {
        let mut held = self.lock();
        held.sessions += 1;
        // The scripts of the session before are closed.
        held.account.release(None);
        held.document.script = None;
        held.lines.begin();
        Arc::make_mut(&mut held.changes).begin();
        let before = std::mem::replace(&mut held.own, own);
        if let Some(record) = before.and_then(Texts::end) {
            held.workers.push(Worker { stop: None, thread: Some(record) });
        }
        held.sessions
    }
}

impl Held {
    /// The editor's document, and the texts that the open session has it looked up in.
    fn texts(&mut self) -> (&mut Document, &mut Texts) {
        (&mut self.document, self.own.as_mut().unwrap_or(&mut self.account))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        end(std::mem::take(&mut self.workers));
    }
}

/// Stops every run first, so that the ends run side by side, and joins them.
fn end(workers: Vec<Worker>) {
    workers.iter().filter_map(|worker| worker.stop.as_ref()).for_each(|stop| stop.now());
    drop(workers);
}

/// What the window kept of a version that was active when the solve was closed.
struct KeptVersion {
    /// The digests of its text and of its closure, and the author class that it had.
    text: String,
    closure: String,
    author: String,
    /// The open script that the text came from, by its id then.
    script: Option<String>,
}

/// A program the solver activated, as the module set of this session holds it.
#[derive(Clone, Debug)]
struct Installed {
    module: String,
    entry: String,
    /// The digest of its text, and how that came.
    text: String,
    came: Came,
    /// The class of the program: the one of its text, or of a less trusted module that it uses.
    author: Author,
    closure: String,
    source: String,
    /// The reference of the check that approved it.
    reference: String,
    /// The id of the open script that its text came from, when one held it at the activation.
    document: Option<String>,
    /// Whether the entry is known to draw: its text publishes a drawing, or a run of it has published one. An entry that
    /// arranges the shell publishes too, and is none.
    draws: bool,
    reads_choices: bool,
    reads_setups: bool,
    /// The type of what it returns, where the language has a literal for each value of it ([`literal_type`]).
    returns: Option<String>,
    /// The name of its one parameter when that takes the rows that the solver marked in its drawing: a `List<Nat>` of an
    /// entry that may publish.
    takes: Option<String>,
    /// The parameters that the solver fills ([`inputs`]); none for a program that is not the solver's own or a fork.
    wants: Vec<Want>,
    /// Why nothing here fills one of its parameters, so that no run can begin.
    unfilled: Option<String>,
    /// Whether it only reads, as far as its check can say: it prepares no preview, returns no word and writes nothing. It may publish
    /// a view, which can be more than a drawing.
    reads: bool,
    publishes: bool,
    /// The shipped modules that it imports by name, each with the digest of the copy that it was checked with.
    uses: Vec<(String, Option<String>)>,
    /// Its own text and the versions of the library that it is made of, with what the solver agreed to for each.
    leans: Vec<overlay::Lean>,
    /// The puzzle/menu identity this installed version was checked for.
    identity: Identity,
}

impl Installed {
    /// Why the turning of a control does not run it, or `None` for one that only reads.
    fn held_back(&self) -> Option<&'static str> {
        if !self.reads {
            Some("it does more than read, so only its own key or button runs it")
        } else if self.publishes && !self.draws {
            Some("whether it only draws is known once its own key or button has run it")
        } else {
            None
        }
    }

    /// Why it does not run: another author wrote a text in it, and the solver's consent for that does not hold, or not for what
    /// it asks.
    fn unagreed(&self, permits: &overlay::Permits) -> Option<LayerError> {
        permits.refusal(&self.leans).map(|why| LayerError::new(NOT_GRANTED, why))
    }

    /// Why it does not run: another text of an import is in use than at its check. The solver checks it again; nothing takes
    /// the other text for it.
    fn outdated(&self, stands: &Stands, code: &'static str) -> Option<LayerError> {
        // A copy that cannot be used is the text of no check.
        let now = |place| stands.get(place).map(|stand| stand.as_ref().map_or("", |stand| &*stand.digest));
        let (place, _) = self.uses.iter().find(|(place, then)| now(place) != then.as_deref())?;
        let why = format!("another text of {place} is in use since {} was checked", self.module);
        Some(LayerError::new(code, format!("{why}; check and activate it again")))
    }
}

/// What a run started on; a change of any of these voids it.
#[derive(Clone, Debug)]
pub(crate) struct Basis {
    /// The open script that the run's text came from; `None` when no one script had it, and for the session of now.
    script: Option<String>,
    /// The changes of each script by then, and of the editor's field ([`Document::changes`]).
    texts: Arc<Changes>,
    field: u64,
    choices: Option<ChoiceRevision>,
    revision: Revision,
    profile: SessionProfile,
    /// Where the move history stands. It voids nothing by itself.
    moves: HistoryPosition,
    /// Whether the session stood at its solved state (Full or Jumble).
    solved: bool,
    /// The solve that it was asked in ([`c600_command::CommandLayer::beginnings`]). It voids a filter's request alone: a
    /// result, a drawing and a change of the shell are of a state or of none.
    begun: u64,
}

impl Basis {
    fn of(turns: &mut Turns) -> Result<Basis, String> {
        let (texts, field) = {
            let held = turns.programs.bench.lock();
            (held.changes.clone(), held.document.changes)
        };
        let layer = turns.layer()?;
        let Position { revision, moves, .. } = layer.position();
        let choices = Some(layer.choice_revision());
        let solved = match layer.jumbled() {
            Some(jumbled) => jumbled.state().moved_count() == 0,
            None => layer.snapshot().digest() == layer.kernel().solved().digest(),
        };
        let (profile, begun) = (layer.profile(), layer.beginnings());
        Ok(Basis { script: None, texts, field, choices, revision, profile, moves, solved, begun })
    }

    /// The last change of the text of `script`. A run whose script is not known stands on whatever the field has.
    fn text(&self, script: Option<&str>) -> u64 {
        script.map_or(self.field, |id| self.texts.of(id))
    }

    /// What of `now` is not what the run started on, in words; a change of its own script counts when `document` says so.
    pub(crate) fn changed(&self, now: &Basis, document: bool) -> Option<LayerError> {
        run_is_stale(&self.revision, &now.revision).or_else(|| self.beside(now, document))
    }

    /// As [`Basis::changed`], of what is not the state's own revision.
    fn beside(&self, now: &Basis, document: bool) -> Option<LayerError> {
        let what = if self.profile != now.profile {
            "profile"
        } else if document && self.text(self.script.as_deref()) != now.text(self.script.as_deref()) {
            "document"
        } else if self.choices.is_some() && self.choices != now.choices {
            "choice"
        } else {
            return None;
        };
        let detail = format!("the {what} changed after the run started, so its result is void");
        Some(LayerError::new(code::REVISION_CHANGED, detail))
    }

    pub(crate) fn moves(&self) -> HistoryPosition {
        self.moves
    }

    /// The digest of the state.
    pub(crate) fn digest(&self) -> &str {
        &self.revision.digest
    }

    pub(crate) fn is_solved(&self) -> bool {
        self.solved
    }

    pub(crate) fn mode(&self) -> &str {
        &self.revision.mode
    }
}

/// A run in progress.
struct Flight {
    job: u64,
    command: String,
    request: String,
    program: Installed,
    /// The name of the program's script at the start.
    script: Option<String>,
    /// The inputs that the solver gave it, and whether the turning of a control started it.
    filled: Filled,
    control: bool,
    basis: Basis,
    /// The runtime's program that the run started with.
    path: PathBuf,
    /// The opening of the session that the run started in, for the changes of the shell that it may stage.
    launch: Option<overlay::Launch>,
    /// Whether the layer ended the job while the run went on, or the program did ([`Flight::refused`]): the run is stopped, and
    /// its end counts for nothing.
    over: bool,
    /// Why the program ended the run: the solver's consent for a text in it does not hold any more. The job ends once the run
    /// has.
    refused: Option<Box<LayerError>>,
    /// Whether the solver ended it, and not a newer run of its row, another state or the end of a consent.
    stopped: bool,
    /// What the ended run left, while a worker computes the preview of its word. The run goes on until the preview is there or
    /// is none, so its end says which.
    waiting: Option<Box<Waiting>>,
    /// Where the run stands, or stood.
    stands: Box<Standing>,
    messages: Receiver<Message>,
    /// Whether the run has published a drawing, whatever became of it.
    published: Arc<AtomicBool>,
    stop: Arc<Stop>,
    bench: Bench,
}

impl Flight {
    /// Where the run stands, for the panel, with the number of the share that a press gives.
    fn stands(&self) -> Json {
        self.stands.question.as_ref().map_or(Json::Null, |question| {
            let [steps, time] = self.stop.shares();
            json::object([
                ("limit", text(if question.limit == Limit::Steps { "steps" } else { "time" })),
                ("share", Json::Int((steps + time + 1) as i64)),
                ("detail", text(question.words.clone())),
            ])
        })
    }
}

impl Drop for Flight {
    /// A flight that is dropped before its run ended stops the run, without waiting for it. A run that is stopped ends
    /// its runtime itself; one that had ended left it in its last message.
    fn drop(&mut self) {
        self.stop.ask();
        while let Ok(message) = self.messages.try_recv() {
            if let Message::End(End { runtime: Some(runtime), .. }) = message {
                self.bench.retire(runtime);
            }
        }
    }
}

/// An ended run whose word is on its way to a preview ([`Turns::hand_run`]).
struct Waiting {
    ran: Box<Ran>,
    word: RunWord,
}

/// A run at a limit of its own (KN7.7, KN7.10; OV-11; owner, 31 December 2026). It keeps what it has and does nothing, and
/// each press of the solver gives it one more share ([`m6h_run_share`]). Its thread waits for the answer and holds nothing of
/// the session, so the solver turns, saves and closes as ever.
#[derive(Default)]
struct Standing {
    /// The question that the run waits for.
    question: Option<Question>,
    /// Whether the run has stood: from then on a turn does not end it (`CommandLayer::let_stand`).
    stood: bool,
    /// Whether the run was ended while it stood: its end is the one of its limit.
    refused: bool,
}

struct Question {
    /// What one run may take, in words.
    words: String,
    limit: Limit,
    /// Dropped without an answer, it is a no.
    answer: Sender<()>,
}

/// What a run's thread tells the frame thread.
enum Message {
    /// A read of the session's journal, which the reading copy does not hold: the frame thread answers it.
    Journal {
        arg: Vec<u8>,
        ty: QTy,
        answer: Sender<Result<Value, &'static str>>,
    },
    /// The run stands at a limit and asks for another share.
    Stands(Question),
    End(End),
}

/// The end of a run, with the runtime for the next one, unless the run was stopped.
struct End {
    runtime: Option<Runtime>,
    ran: Result<Box<Ran>, LayerError>,
}

/// What a run that ended with an output left.
struct Ran {
    output: String,
    /// The output as the end of the run keeps it.
    left: Left,
    /// The letters that the entry returned, if it returned a word.
    word: Option<Vec<i32>>,
    /// The word for the solver's preview and the digest of its block, when the boundary admitted it.
    offer: Option<(Vec<i32>, [u8; 32])>,
    /// Why a returned word is no preview: the boundary's refusal. Of a run that stood, also what has changed since it read.
    withheld: Option<LayerError>,
    /// The changes of the shell that the run staged ([`Collector::finish`]).
    staged: Option<Json>,
    /// The words of the output and of the proposals, by their literal digests, with the block of each group.
    handed: Vec<(String, Vec<String>)>,
    /// The view that the run drew.
    drawn: Option<Drawn>,
    store: RunStore,
}

impl Ran {
    /// Whether the run only read or drew: it gives no word, asks nothing of the shell and keeps nothing.
    fn only_shows(&self) -> bool {
        self.word.is_none() && self.offer.is_none() && self.staged.is_none() && self.store.records.is_empty()
    }
}

/// The newest run's status, for the panel.
struct Run {
    job: u64,
    row: String,
    /// The inputs that it had.
    filled: Filled,
    status: &'static str,
    error: Option<LayerError>,
    part: Part,
    /// Whether the solver ended it: one that stood at a limit ends as failed all the same, with that limit.
    stopped: bool,
}

/// Where a result stands on its way to the puzzle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// A value, or a word that is no preview: another run gives the next one.
    Value,
    /// Changes of the shell. They stand on no state of the puzzle, so no later change of it voids them; the overlay
    /// decides about them.
    Staged,
    /// The word is the pending preview.
    Preview,
    /// The solver committed the preview.
    Committed,
    /// What the run stood on changed before a commit.
    Void,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::Value => "value",
            Stage::Staged => "staged",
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
    /// The inputs of its run.
    filled: Filled,
    basis: Basis,
    output: String,
    word: Option<Vec<i32>>,
    /// The word's block, when the boundary admitted the word.
    block: Option<String>,
    stage: Stage,
    preview: Option<u64>,
    /// The label that the preview shows of its word's source (OV-5).
    label: Option<Json>,
    commit: Option<String>,
    /// The changes of the shell that the run staged, and the number that the overlay knows the run by.
    operations: Option<Json>,
    change: Option<u64>,
    /// The filter that the run asked for instead: the window presses its button, once for this job. It goes with the
    /// opening, the epoch, the solve and the version of the script that it was asked in ([`track`]).
    filter: Option<Box<Wanted>>,
    /// Why the word is no preview, or why the result is void.
    why: Option<LayerError>,
}

/// What the word of an open preview was made from: the version of a script, and the inputs of that run.
struct Proposed {
    row: String,
    /// The open script that the text came from, and the digest of that text.
    document: Option<String>,
    text: String,
    filled: Filled,
}

/// The changes of a completed run on their way to the overlay ([`deliver`]).
struct Staged {
    job: u64,
    command: String,
    answer: Json,
    launch: overlay::Launch,
}

/// The filter that a run asked for, and the command that began the run.
struct Wanted {
    ask: FilterAsk,
    launch: overlay::Launch,
    command: String,
}

/// A session's programs: the module set, the run in progress and the last results. The session holds it, so a session
/// switch drops it, and it may move to the key worker with the session.
pub struct Programs {
    bench: Bench,
    /// The session's token ([`Bench::begin`]).
    session: u64,
    policy: HostPolicy,
    /// What was checked and is active, for each puzzle by itself.
    modules: ModuleSets,
    installed: BTreeMap<String, Installed>,
    /// The program jobs that this host took and does not run yet: another program's wait for [`Turns::take_job`].
    taken: VecDeque<ProgramJob>,
    /// The runtime's program (`c600-runtime`).
    runtime: Option<PathBuf>,
    /// The runtime of the last run, whose process serves the next one.
    idle: Option<Runtime>,
    /// The safety stop of a run and of the runtime's start: [`RUN_DEADLINE`], or a test's own.
    pub(crate) deadline: Duration,
    flight: Option<Flight>,
    run: Option<Run>,
    ends: Ends,
    result: Option<Found>,
    /// Of what each open preview of a run's word is, by its number: a later run has a result of its own while it stays.
    proposed: BTreeMap<u64, Proposed>,
    staged: Option<Box<Staged>>,
    /// The session's provenance reader, which finds a run's blocks and picks there (BND.24); `None` in a session without
    /// one, whose layer takes no word of a run.
    reader: Option<Reader>,
    /// What the programs drew.
    pub(crate) views: OwnViews,
    /// What the script that waits asks for, and the kept inputs.
    inputs: Box<Inputs>,
}

impl Drop for Programs {
    fn drop(&mut self) {
        self.set_idle(None);
    }
}

impl Programs {
    /// The programs of a session whose layer has `reader` as its provenance reader.
    pub fn over(reader: Option<&Reader>) -> Programs {
        let policy = HostPolicy::v1();
        Programs {
            bench: Bench::default(),
            session: 0,
            modules: ModuleSets::new(contract(), checker(), Some(policy.clone())),
            policy,
            installed: BTreeMap::new(),
            taken: VecDeque::new(),
            runtime: None,
            idle: None,
            deadline: RUN_DEADLINE,
            flight: None,
            run: None,
            ends: Ends::default(),
            result: None,
            proposed: BTreeMap::new(),
            staged: None,
            reader: reader.cloned(),
            views: OwnViews::new(),
            inputs: Box::default(),
        }
    }

    /// Keeps a thread that the session started for work that ends by itself, so that the host's end joins it.
    pub(crate) fn hold(&self, thread: JoinHandle<()>) {
        self.bench.hold(None, thread);
    }

    /// The threads that have returned, for the next thread to join: its own work drops them at its end.
    pub(crate) fn past(&self) -> impl Send + 'static {
        self.bench.past()
    }

    /// The session in `folder` begins in the host that holds `bench`, with its texts as `whose` says.
    pub(crate) fn begin(&mut self, bench: &Bench, folder: &Path, whose: Whose) {
        let own = match whose {
            Whose::Account => None,
            Whose::Run => Some(Texts::of(Some(Record::new(folder)))),
            Whose::Copy(record) => Some(Texts::of(record)),
        };
        (self.bench, self.session) = (bench.clone(), bench.begin(own));
    }

    /// The host's hold on what outlives this session.
    pub(crate) fn bench(&self) -> &Bench {
        &self.bench
    }

    /// Keeps `runtime` for the next run; the one kept before ends off this thread.
    fn set_idle(&mut self, runtime: Option<Runtime>) {
        if let Some(old) = std::mem::replace(&mut self.idle, runtime) {
            self.bench.retire(old);
        }
    }

    /// Checks and activates the program of the editor's answer `bundle` ([`m6h_set_program`]), whose text the open script
    /// `document` holds, for the host-selected `session_identity` and `session_profile`. With `kept` it is a version that was
    /// active when the solve was closed, whose text the editor's field need not have ([`m6h_restore_program`]). Its answer, and
    /// the reference of its check.
    fn install(
        &mut self,
        bundle: &Json,
        runtime: &str,
        document: Option<String>,
        kept: Option<&KeptVersion>,
        session_identity: &Identity,
        session_profile: Profile,
    ) -> Result<(Json, String), Failure> {
        let field = |key: &str| {
            let text = bundle.get(key).and_then(Json::as_str);
            text.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("the program has no `{key}`")))
        };
        let differs = |detail: String| (M6H_E_HOST, format!("{MODULE_NOT_CHECKED}: {detail}"));
        let mismatch = |detail: String| (M6H_E_HOST, format!("{IDENTITY_MISMATCH}: {detail}"));
        let refused = |refusal: c600_module::Refusal| (M6H_E_HOST, format!("{}: {}", refusal.code, refusal.detail));
        let (module, code) = (field("module")?, field("text")?.as_bytes());
        let (manifest, lock) = (field("manifest")?.as_bytes(), field("lock")?.as_bytes());
        // The host's own knowledge of the session and document decides profile, puzzle/identity, menu and author.
        if let Some(named_profile) = bundle.get("profile") {
            let Some(p) = named_profile.as_str().filter(|p| *p == session_profile.name()) else {
                return Err(differs(format!(
                    "the program names another profile than the session's `{}`",
                    session_profile.name()
                )));
            };
            let _ = p;
        }
        let open_puzzle = puzzle_name(session_identity);
        if let Some(named_puzzle) = bundle.get("puzzle") {
            let Some(p) = named_puzzle.as_str().filter(|p| *p == open_puzzle) else {
                let got = named_puzzle.as_str().unwrap_or("unknown");
                return Err(mismatch(format!(
                    "the program was checked for `{got}`, not the open `{open_puzzle}` solve; check and activate it again"
                )));
            };
            let _ = p;
        }
        if let Some(named_identity) = bundle.get("identity") {
            let parsed = provenance::parse(named_identity.canonical().as_bytes())
                .and_then(|j| Identity::from_json(&j).ok())
                .ok_or_else(|| mismatch("the program names a malformed model identity".to_owned()))?;
            if let Some(bad_field) = session_identity.differing(&parsed) {
                return Err(mismatch(format!(
                    "the program was checked for another puzzle or menu (`{bad_field}` differs); check and activate it again"
                )));
            }
        }
        let written = sha256_hex(code);
        let came = match kept {
            None => {
                let held = self.bench.lock();
                if held.document.digest.as_ref() != Some(&written) {
                    return Err(differs("the program's text is not the text in the editor".to_owned()));
                }
                held.document.came.clone()
            }
            Some(kept) => {
                if kept.text != written {
                    return Err(differs("its text is not the one that was active".to_owned()));
                }
                if self.modules.of(session_identity).active(module).is_some() {
                    return Err(differs(format!("a version of {module} is active already")));
                }
                // Whose it is says the host's own record, as of a text that is opened. The kept word can only refuse.
                let came = self.bench.lock().texts().1.find(&written);
                if texts::author(&came).name() != kept.author {
                    return Err(differs("nothing says any more whose script it is".to_owned()));
                }
                came
            }
        };
        let class = texts::author(&came);
        // An author the bundle does not name is unknown, never the solver.
        let named = bundle.get("author").and_then(Json::as_str).unwrap_or(Author::Unknown.name());
        if named != class.name() {
            let detail = format!("the program names the author class `{named}`, and its text is `{}`", class.name());
            return Err(differs(detail));
        }
        // The host resolves the imports of a script itself, from the copies that it has in use.
        let stands = self.bench.stands();
        let script = Script::read(code).map(|script| script.assemble(class, &stands, contract(), checker()));
        let mut script = script.transpose().map_err(|why| (M6H_E_HOST, format!("{}: {}", why.code, why.words)))?;
        // The text is of `class`, and what runs is as trusted as its least trusted module.
        let whole = script.as_ref().map_or(class, |script| script.author);
        if let Some(script) = script.as_mut().filter(|_| *session_identity != Identity::full()) {
            let mut m = Manifest::read(&script.package.manifest).map_err(refused)?;
            m.supports = vec![session_identity.clone()];
            script.package.manifest = m.bytes();
            script.package.lock = resolve(&script.package.manifest, &script.package.files).map_err(refused)?.bytes();
        }
        let files = Files::new().with(field("file")?, code);
        let (manifest, lock, files) = script.as_ref().map_or((manifest, lock, &files), |script| {
            (&*script.package.manifest, &*script.package.lock, &script.package.files)
        });
        let used = script.iter().flat_map(|script| &script.used).filter(|used| !used.pinned);
        let uses: Vec<_> =
            used.map(|used| (used.module.clone(), used.copy.as_ref().map(|copy| copy.1.clone()))).collect();
        let verified = verify(manifest, lock, files, session_identity).map_err(refused)?;
        let entries = entries(&verified.program, module);
        let told = bundle.get("entries").and_then(Json::as_array).unwrap_or_default();
        if !told.iter().map(Json::as_str).eq(entries.iter().map(|entry| Some(&**entry))) {
            return Err(differs(format!("the program's entries are not what `{module}` exports")));
        }
        if class == Author::ForkedBuiltIn {
            let lineage: Vec<&str> = texts::lineage(&came).iter().map(String::as_str).collect();
            self.policy = self.policy.clone().with_lineage(module, &lineage);
            self.modules.set_policy(Some(self.policy.clone()));
        }
        let modules = self.modules.of(session_identity);
        let entry = |function: &String| Entry {
            module: module.to_owned(),
            function: function.clone(),
            author: class,
            profile: session_profile,
            grant: Grant::none(),
            policy: Policy::interim(),
        };
        let checked: Vec<Entry> = entries.iter().map(entry).collect();
        let candidate = match &script {
            Some(script) => modules.check_script(script, &checked),
            None => modules.check(manifest, lock, files, &checked),
        }
        .map_err(refused)?;
        let closure = hex(&candidate.digest);
        if closure != field("closure")? {
            if uses.is_empty() {
                return Err(differs("the program's text is not the version that the editor activated".to_owned()));
            }
            let names = uses.iter().map(|(place, _)| &**place).collect::<Vec<_>>().join(" or ");
            let why = format!("another text of {names} is in use now than at this script's check; check it again");
            return Err(differs(why));
        }
        if kept.is_some_and(|kept| kept.closure != closure) {
            return Err(differs("what it imports is not what it was active with".to_owned()));
        }
        let report = c600_check::check(&verified.program).map_err(|error| differs(error.to_string()))?;
        let texts = script.iter().flat_map(|script| &script.used).flat_map(Used::all);
        let root = (!self.bench.is_the_solvers(&written, &came)).then_some((module, &*written, &came));
        let leans = overlay::leans(&self.bench.permits(), root, texts, &stands, (&verified.program, &report));
        let leans = leans.map_err(|why| (M6H_E_HOST, format!("{NOT_GRANTED}: {why}")))?;
        let expected = modules.active(module);
        let activation = modules
            .activate_module(module, expected, candidate.digest, CheckReference(candidate.reference.0))
            .map_err(refused)?;
        // The next start of the program knows whose text it is, also when it never ran.
        self.bench.activated(module, &written, &came);
        if let Some(id) = &document {
            self.bench.goes_on(id, &leans);
        }
        // An entry that the new version does not export has no program any more.
        self.installed.retain(|_, program| program.module != module);
        let reference = hex(&candidate.reference.0);
        let drawing = drawing(&verified.program, module, &report);
        let reads_row = |entry: &str, row: &str| {
            report.summary(module, entry).is_some_and(|summary| summary.rows.contains(&Row::Read(row.into())))
        };
        let functions = || verified.program.modules.iter().filter(|m| m.name == module).flat_map(|m| &m.functions);
        for entry in &entries {
            let (draws, takes) = drawing.get(entry).cloned().unwrap_or_default();
            let function = functions().find(|f| f.name == *entry);
            let params = function.map(|f| f.params.as_slice()).unwrap_or_default();
            let own = matches!(whole, Author::Own | Author::ForkedBuiltIn);
            let wants = if own { inputs::wants(params) } else { Vec::new() };
            let unfilled = inputs::without(params, own).filter(|_| takes.is_none());
            let summary = report.summary(module, entry);
            let publishes = summary.is_some_and(|summary| summary.rows.contains(&Row::View));
            let reads = summary.is_some_and(only_reads) && function.is_some_and(|f| !may_hold_word(&f.result.ty));
            let program = Installed {
                module: module.to_owned(),
                entry: entry.clone(),
                text: written.clone(),
                came: came.clone(),
                author: whole,
                closure: closure.clone(),
                source: written.clone(),
                reference: reference.clone(),
                document: document.clone(),
                draws,
                reads_choices: reads_row(entry, kernel_rows::CHOICES),
                reads_setups: reads_row(entry, kernel_rows::SETUPS),
                returns: function.and_then(|f| literal_type(&f.result)),
                takes,
                wants,
                unfilled,
                reads,
                publishes,
                uses: uses.clone(),
                leans: leans.clone(),
                identity: session_identity.clone(),
            };
            self.installed.insert(row_id(module, entry), program);
        }
        self.follow_inputs(false);
        // The window has other controls to show.
        self.views.changed();
        let runtime = (!runtime.is_empty()).then(|| PathBuf::from(runtime));
        if runtime != self.runtime {
            self.set_idle(None);
            self.runtime = runtime;
        }
        let previous = activation.previous.map_or(Json::Null, |digest| text(hex(&digest)));
        let answer = json::object([
            ("version", Json::Int(PROGRAMS_VERSION)),
            ("module", text(module)),
            ("rows", Json::Array(entries.iter().map(|entry| text(row_id(module, entry))).collect())),
            ("closure", text(closure)),
            ("previous", previous),
            ("puzzle", text(open_puzzle)),
            ("identity", identity_json(session_identity)),
        ]);
        Ok((answer, reference))
    }

    /// Ends a wait whose program is no longer the active one, or that asks for a click while the solve is `jumbled`.
    fn follow_inputs(&mut self, jumbled: bool) {
        let active = |row: &str, closure: &str| self.installed.get(row).is_some_and(|now| now.closure == closure);
        if self.inputs.hold(jumbled, active) {
            self.views.changed();
        }
    }

    /// The newest run, with what it is for the panel of the solver's own views.
    pub(crate) fn run_answer(&self) -> Json {
        self.run.as_ref().map_or(Json::Null, |run| {
            let (code, detail) = words(run.error.as_ref());
            let flight = self.flight.as_ref().filter(|flight| flight.job == run.job);
            let ended = || self.ends.of(run.job).unwrap_or_default();
            json::object([
                ("job", Json::Int(run.job as i64)),
                ("row", text(run.row.clone())),
                ("status", text(run.status)),
                ("shares", shares_json(flight.map_or_else(ended, |flight| flight.stop.shares()))),
                ("stands", flight.map_or(Json::Null, Flight::stands)),
                ("view", run.part.answer()),
                ("given", inputs::filled_json(&run.filled)),
                ("code", code),
                ("detail", detail),
                ("stopped", Json::Bool(run.stopped)),
            ])
        })
    }

    /// The newest run and the last valid result, as [`m6h_program_result`] answers them.
    fn answer(&self) -> Json {
        let run = self.run_answer();
        let result = self.result.as_ref().map_or(Json::Null, Found::answer);
        json::object([
            ("version", Json::Int(PROGRAMS_VERSION)),
            ("session", Json::Int(self.session as i64)),
            ("run", run),
            ("result", result),
            ("others", self.results_others().map_or(Json::Null, Json::String)),
        ])
    }

    /// Why the last result is not of what the controls of its script show, or `None`: for one that is void or committed, and
    /// while a run of that script is asked for or at work, whose end gives another one. A preview stays open all the same.
    fn results_others(&self) -> Option<String> {
        let found = self.result.as_ref()?;
        let row = row_id(&found.program.module, &found.program.entry);
        let comes = self.inputs.comes(&row) || self.run.as_ref().is_some_and(|run| run.row == row && run.status == "running");
        match found.stage {
            Stage::Preview => {}
            Stage::Value | Stage::Staged if !comes => {}
            _ => return None,
        }
        self.inputs.others(&row, &found.filled)
    }

    /// Whether the pending preview `id` is of a word whose script has another text now than the one that ran, and why it is not of
    /// what the controls of that script show, or `None`. The result names the version that ran and changes with neither: the window
    /// takes a changed one for another end.
    pub(crate) fn preview_marks(&self, id: u64) -> (bool, Option<String>) {
        let Some(of) = self.proposed.get(&id) else { return (false, None) };
        let now = of.document.as_deref().and_then(|script| self.bench.lock().digest(Some(script)));
        (now.is_some_and(|now| now != of.text), self.inputs.others(&of.row, &of.filled))
    }

    /// Whether a run of `row` is the panel's as far as anybody knows: one that has drawn nothing yet and says nothing of a
    /// drawing in its text is not, until it draws.
    pub(crate) fn draws(&self, row: &str) -> bool {
        matches!(self.part(row), Part::Draws)
    }

    /// What a run of `row` that begins now is for the panel. A run of the row whose drawing is shown is the panel's also
    /// when a new text of it says nothing of a drawing: its end takes that drawing away.
    fn part(&self, row: &str) -> Part {
        let draws = self.installed.get(row).is_some_and(|program| program.draws) || self.views.shows(row);
        if draws {
            Part::Draws
        } else {
            Part::Other
        }
    }

    /// Takes note of a drawing that the run `flight` has published: from then on the run and its program are ones that draw.
    fn learn(&mut self, flight: &Flight) {
        if !flight.published.load(Ordering::SeqCst) {
            return;
        }
        let Installed { module, entry, closure, .. } = &flight.program;
        if let Some(program) = self.installed.get_mut(&row_id(module, entry)).filter(|now| now.closure == *closure) {
            program.draws = true;
        }
        if let Some(run) = self.run.as_mut().filter(|run| run.job == flight.job && run.part == Part::Other) {
            run.part = Part::Draws;
            self.views.changed();
        }
    }

    /// The run `flight` ended, with the drawing `drawn` or without one, and left `left`. `error` says why it failed or is void,
    /// or why the word of a completed one is no preview.
    fn ended(
        &mut self,
        flight: &Flight,
        status: &'static str,
        error: Option<LayerError>,
        drawn: Option<Drawn>,
        left: Left,
    ) {
        self.learn(flight);
        let (program, script, filled) = (flight.program.clone(), flight.script.clone(), flight.filled.clone());
        let (run, control, shares) = (filled.clone(), flight.control, flight.stop.shares());
        let why = error.clone();
        self.ends.push(RunEnd { job: flight.job, program, script, filled, control, shares, status, left, why });
        let error = error.filter(|_| status != "completed");
        let Installed { module, entry, closure, takes, .. } = &flight.program;
        let row = row_id(module, entry);
        let begun = self.run.as_ref().filter(|run| run.job == flight.job).map_or(Part::Other, |run| run.part);
        let part = if drawn.is_some() { Part::Drew } else { begun };
        match (&error, status) {
            (_, "completed") => {
                self.views.completed(row.clone(), closure, takes.as_deref(), (&flight.basis, &run), drawn);
            }
            (Some(error), "failed") => self.views.failed(&row, error),
            _ => {}
        }
        self.views.changed();
        self.run = Some(Run { job: flight.job, row, filled: run, status, error, part, stopped: flight.stopped });
    }
}

/// Why the filter that a run asked for is void.
fn filter_over() -> LayerError {
    let why = "the filter that this run asked for was for another solve, mode or version of the script; run it again";
    LayerError::new(code::REVISION_CHANGED, why)
}

impl Found {
    fn answer(&self) -> Json {
        let (code, detail) = words(self.why.as_ref());
        let optional = |value: Option<String>| value.map_or(Json::Null, Json::String);
        let parts = self.block.as_deref().and_then(|block| provenance::read(block.as_bytes()).ok());
        let parts = parts.map(|block| field::parts(&block)).unwrap_or_default();
        let filter = self.filter.as_deref().map_or(Json::Null, |Wanted { ask, command, .. }| {
            let press = Json::Int(evidence::behind(command) as i64);
            json::object([("argument", text(ask.argument())), ("command", text(ask.row())), ("press", press)])
        });
        let change = self.operations.as_ref().filter(|_| self.filter.is_none()).map_or(Json::Null, |operations| {
            let run = self.change.map_or(Json::Null, |run| Json::Int(run as i64));
            // The window names its preview by the script that asks for it.
            json::object([
                ("operations", operations.clone()),
                ("run", run),
                ("module", text(self.program.module.clone())),
                ("entry", text(self.program.entry.clone())),
            ])
        });
        json::object([
            ("job", Json::Int(self.job as i64)),
            ("module", text(self.program.module.clone())),
            ("entry", text(self.program.entry.clone())),
            ("author", text(self.program.author.name())),
            ("profile", text(self.basis.profile.name())),
            ("closure", text(self.program.closure.clone())),
            ("source", text(self.program.source.clone())),
            ("document", text(self.program.text.clone())),
            ("word", self.word.as_deref().map_or(Json::Null, letters)),
            ("block", optional(self.block.clone())),
            ("parts", Json::Array(parts.iter().map(|digest| text(hex(digest))).collect())),
            ("output", text(self.output.clone())),
            ("type", optional(self.program.returns.clone())),
            ("state", text(self.stage.name())),
            ("preview", self.preview.map_or(Json::Null, |id| Json::Int(id as i64))),
            ("label", self.label.clone().unwrap_or(Json::Null)),
            ("commit", optional(self.commit.clone())),
            ("customisation", change),
            ("filter", filter),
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

/// `ty` as a script writes it, where the language has a literal for each value of it (`list<Nat>(1, 2)`); `None` for any
/// other, such as an identity, a digest, a verdict or a display value. With it the window copies what a run left as a text
/// that a script takes.
fn literal_type(ty: &QTy) -> Option<String> {
    let plain = match &ty.ty {
        _ if ty.display => return None,
        Ty::Unit => "Unit",
        Ty::Bool => "Bool",
        Ty::Nat => "Nat",
        Ty::Int => "Int",
        Ty::Rat => "Rat",
        Ty::Q5 => "Q5",
        Ty::Text => "Text",
        Ty::Word => "Word",
        Ty::List(one) => return Some(format!("List<{}>", literal_type(one)?)),
        Ty::Set(one) => return Some(format!("Set<{}>", literal_type(one)?)),
        Ty::Map(key, value) => return Some(format!("Map<{}, {}>", literal_type(key)?, literal_type(value)?)),
        Ty::Record(fields) if fields.is_empty() => "record {}",
        Ty::Record(fields) => {
            let fields = fields.iter().map(|(name, field)| Some(format!("{name}: {}", literal_type(field)?)));
            return Some(format!("record {{ {} }}", fields.collect::<Option<Vec<_>>>()?.join(", ")));
        }
        _ => return None,
    };
    Some(plain.to_owned())
}

/// The entries that a check of `module` covers, in the module's order: its exported commands and views, or its
/// exported functions when it has neither (the editor library's rule).
pub(crate) fn entries(program: &c600_ir::Program, module: &str) -> Vec<String> {
    let functions = || program.modules.iter().filter(|m| m.name == module).flat_map(|m| &m.functions);
    let runnable: Vec<String> = functions()
        .filter(|f| f.exported && matches!(f.kind, FnKind::Command | FnKind::View))
        .map(|f| f.name.clone())
        .collect();
    if runnable.is_empty() {
        functions().filter(|f| f.exported && f.kind == FnKind::Helper).map(|f| f.name.clone()).collect()
    } else {
        runnable
    }
}

/// Whether an entry with the effects of `summary` changes nothing and prepares nothing, whatever it publishes to the view.
fn only_reads(summary: &c600_check::Summary) -> bool {
    let more = |row: &Row| matches!(row, Row::Workspace(_) | Row::Preview(_) | Row::Unknown);
    summary.vars.is_empty()
        && summary.unresolved.is_empty()
        && !summary.effects.contains(&Effect::PreparePreview)
        && !summary.effects.contains(&Effect::ChangeWorkspace)
        && !summary.rows.iter().any(more)
}

/// Whether a value of type `ty` may hold a word. A type that says nothing of its parts may.
pub(crate) fn may_hold_word(ty: &Ty) -> bool {
    match ty {
        Ty::Word | Ty::MenuWord | Ty::CompressedWord | Ty::Var(_) | Ty::Fn(_) | Ty::Named { .. } => true,
        Ty::Record(fields) => fields.iter().any(|(_, field)| may_hold_word(&field.ty)),
        _ => ty.parts().into_iter().any(|part| may_hold_word(&part.ty)),
    }
}

/// Which functions of `module` may publish to the view, by name, each with whether its text publishes a drawing and with
/// the name of its one parameter when that is a `List<Nat>`.
fn drawing(
    program: &c600_ir::Program,
    module: &str,
    report: &c600_check::Report,
) -> BTreeMap<String, (bool, Option<String>)> {
    let functions = program.modules.iter().filter(|m| m.name == module).flat_map(|m| &m.functions);
    let draws = |name: &str| report.summary(module, name).is_some_and(|summary| summary.rows.contains(&Row::View));
    let list = |ty: &Ty| matches!(ty, Ty::List(item) if item.ty == Ty::Nat && !item.display);
    functions
        .filter(|f| draws(&f.name))
        .map(|f| {
            let takes = match f.params.as_slice() {
                [one] if list(&one.ty.ty) && !one.ty.display => Some(one.name.clone()),
                _ => None,
            };
            (f.name.clone(), (publishes_drawing(program, report, module, &f.name), takes))
        })
        .collect()
}

/// Whether nothing gives the entry `name` of `module` its parameters while the script is not the solver's own. Rows that are
/// marked in its drawing it gets ([`drawing`]).
pub(crate) fn only_own_inputs(
    program: &c600_ir::Program,
    report: &c600_check::Report,
    module: &str,
    name: &str,
) -> bool {
    let functions = program.modules.iter().filter(|m| m.name == module).flat_map(|m| &m.functions);
    let marked = drawing(program, module, report).get(name).is_some_and(|(_, takes)| takes.is_some());
    !marked && functions.filter(|f| f.name == name).any(|f| inputs::without(&f.params, false).is_some())
}

/// Whether `function` of `module`, or a function that it may call, publishes a drawing that is written out in the call. A
/// record that comes there by a name is not looked for: the first run says it ([`Programs::learn`]).
fn publishes_drawing(program: &c600_ir::Program, report: &c600_check::Report, module: &str, function: &str) -> bool {
    fn written(of: &Expr) -> bool {
        let drawing = |value: &Expr| matches!(value, Expr::Record(fields) if is_drawing(fields.iter().map(|(name, _)| name.as_str())));
        matches!(of, Expr::PublishView { value } if drawing(value)) || of.children().into_iter().any(written)
    }
    let (mut seen, mut todo) = (BTreeSet::new(), vec![(module.to_owned(), function.to_owned())]);
    while let Some(next) = todo.pop() {
        let mut functions = program.modules.iter().filter(|m| m.name == next.0).flat_map(|m| &m.functions);
        if functions.any(|f| f.name == next.1 && written(&f.body)) {
            return true;
        }
        let reaches = report.summary(&next.0, &next.1).map(|summary| summary.reaches.clone()).unwrap_or_default();
        if seen.insert(next) {
            todo.extend(reaches.into_iter().filter(|reached| !seen.contains(reached)));
        }
    }
    false
}

/// Brings the session's programs up to date: takes the end of the run in progress, follows the last result to its commit
/// or voids it, and starts the next waiting job of a program that is installed here. Another program job stays for
/// [`Turns::take_job`]. It never waits for a run.
pub(crate) fn run_jobs(turns: &mut Turns) -> Result<(), String> {
    if let Some(flight) = turns.programs.flight.take() {
        turns.programs.flight = follow(turns, flight)?;
    }
    track(turns)?;
    let bench = turns.programs.bench.clone();
    bench.see_files(turns.services());
    let live = turns.live_jobs();
    let named = || live.iter().filter_map(|job| Some((job.job, job.row.as_deref()?)));
    turns.programs.views.bind(named());
    turns.programs.inputs.bind(named());
    let jumbled = turns.layer()?.jumbled().is_some();
    turns.programs.follow_inputs(jumbled);
    if turns.programs.flight.is_none() {
        start(turns)?;
    }
    Ok(())
}

fn cancelled() -> LayerError {
    LayerError::new(CANCELLED_BY_USER, "the run was cancelled")
}

/// The shares of steps and of time that a run had.
fn shares_json([steps, time]: [u64; 2]) -> Json {
    json::object([("steps", Json::Int(steps as i64)), ("time", Json::Int(time as i64))])
}

/// Gives the run that stands the share with the number `share`, for one press of the solver. A press for another run, or for
/// a question that has its answer, gives nothing.
fn give_share(turns: &mut Turns, job: u64, share: u64) -> Result<(), LayerError> {
    let refuse = |why: &str| Err(LayerError::new(code::REVISION_CHANGED, why));
    let live = turns.live_jobs().iter().any(|live| live.job == job);
    let Some(flight) = turns.programs.flight.as_mut().filter(|flight| live && flight.job == job && !flight.over) else {
        return refuse("this run does not go on any more");
    };
    let [steps, time] = flight.stop.shares();
    let Some(question) = flight.stands.question.take_if(|_| share == steps + time + 1) else {
        return refuse("the run does not stand at this question any more");
    };
    // Counted before the run goes on, so the record never has fewer than the run.
    let given = if question.limit == Limit::Steps { &flight.stop.steps } else { &flight.stop.time };
    given.fetch_add(1, Ordering::SeqCst);
    let _ = question.answer.send(());
    turns.programs.views.changed();
    Ok(())
}

/// Looks at the run `flight`, and gives it back while it goes on. Its end is reported to the layer exactly once, also when
/// the layer ended the job meanwhile: a newer job of the same row waits for that report (LI.23).
fn follow(turns: &mut Turns, mut flight: Flight) -> Result<Option<Flight>, String> {
    turns.programs.learn(&flight);
    if !flight.over && !turns.live_jobs().iter().any(|job| job.job == flight.job) {
        // The layer ended the job (`job.stop`, a commit, an undo, a newer job of its row).
        flight.over = true;
        let stood = flight.stands.question.take().is_some();
        let status = turns.layer()?.outcome(&flight.command, &flight.request).map(|receipt| receipt.status);
        flight.stopped = matches!(status, Some(Status::Cancelled(CancelReason::ByUser)));
        match status {
            Some(Status::Cancelled(CancelReason::ReplacedRevision)) => {
                flight.stop.ask();
                let now = Basis::of(turns)?;
                let another = || LayerError::new(code::REVISION_CHANGED, "another solve began, so the result is void");
                let error = flight.basis.changed(&now, true).unwrap_or_else(another);
                turns.programs.ended(&flight, "void", Some(error), None, Left::default());
            }
            // The solver ended a run that stood. It has its no, and with it the end of its limit, which its thread sends.
            _ if stood => flight.stands.refused = true,
            _ => {
                flight.stop.ask();
                turns.programs.ended(&flight, "cancelled", None, None, Left::default());
            }
        }
    }
    if !flight.over {
        // A consent ended while the run went on.
        if let Some(error) = flight.program.unagreed(&turns.programs.bench.permits()) {
            (flight.over, flight.stands.question) = (true, None);
            flight.stop.ask();
            turns.programs.ended(&flight, failure(&error), Some(error.clone()), None, Left::default());
            flight.refused = Some(Box::new(error));
        }
    }
    if let Some(waiting) = flight.waiting.take() {
        if flight.over {
            turns.finish_job(flight.job, Err(flight.refused.take().map_or_else(cancelled, |error| *error)));
            return Ok(None);
        }
        return land(turns, flight, waiting);
    }
    loop {
        let ran = match flight.messages.try_recv() {
            Ok(Message::Journal { arg, ty, answer }) => {
                // The journal is the session's own. After a turn it is not the one of the revision that the run reads.
                let layer = turns.layer()?;
                let older = flight.stands.stood && run_is_stale(&flight.basis.revision, layer.revision()).is_some();
                let read = if older { Err(code::REVISION_CHANGED) } else { kernel_rows::journal(layer, &arg, &ty) };
                let _ = answer.send(read);
                continue;
            }
            Ok(Message::Stands(question)) => {
                // Without its job in the layer the run is over, and gets no answer but no.
                if !flight.over {
                    flight.stands.stood = turns.layer()?.let_stand(flight.job);
                    flight.stands.question = Some(question);
                    turns.programs.views.changed();
                }
                continue;
            }
            Ok(Message::End(end)) => {
                // A runtime serves the next run only while the session names its program.
                match end.runtime {
                    Some(runtime) if turns.programs.runtime.as_ref() == Some(&flight.path) => {
                        turns.programs.set_idle(Some(runtime));
                    }
                    Some(runtime) => turns.programs.bench.retire(runtime),
                    None => {}
                }
                end.ran
            }
            Err(TryRecvError::Empty) => return Ok(Some(flight)),
            Err(TryRecvError::Disconnected) => {
                Err(LayerError::new(RUNTIME_LOST, "the run's thread ended without a result"))
            }
        };
        if flight.over {
            if flight.stands.refused {
                let error = ran.err().unwrap_or_else(cancelled);
                turns.programs.ended(&flight, "failed", Some(error), None, Left::default());
            }
            turns.finish_job(flight.job, Err(flight.refused.take().map_or_else(cancelled, |error| *error)));
            return Ok(None);
        }
        return finish(turns, flight, ran);
    }
}

/// Has the host look at the text of the script that `program` came from, before a run of it begins and before it counts.
fn look(turns: &mut Turns, program: &Installed) {
    if let Some(id) = &program.document {
        let bench = turns.programs.bench.clone();
        bench.look(id, turns.services());
    }
}

/// Why the run `flight` is void now: what it stood on changed, another text of an import is in use, or a consent is gone.
fn void(turns: &mut Turns, flight: &Flight) -> Result<Option<LayerError>, String> {
    if let Some(why) = flight.program.unagreed(&turns.programs.bench.permits()) {
        return Ok(Some(why));
    }
    let outdated = outdated(turns, flight);
    Ok(flight.basis.changed(&Basis::of(turns)?, true).or(outdated))
}

fn outdated(turns: &mut Turns, flight: &Flight) -> Option<LayerError> {
    look(turns, &flight.program);
    flight.program.outdated(&turns.programs.bench.stands(), code::REVISION_CHANGED)
}

/// Ends the run `flight`, which left nothing that counts, with the reason `error`.
fn fail(turns: &mut Turns, flight: &Flight, error: LayerError) {
    turns.finish_job(flight.job, Err(error.clone()));
    turns.programs.ended(flight, failure(&error), Some(error), None, Left::default());
}

/// Ends the run whose word a worker computes when it is void by now, as a run in progress is; the computation ends with it.
/// The host asks before it takes the worker's results in, so that no preview of a void run is ever shown.
pub(crate) fn judge_waiting(turns: &mut Turns) -> Result<(), String> {
    let waits = |flight: &mut Flight| flight.waiting.is_some() && !flight.over;
    let Some(flight) = turns.programs.flight.take_if(waits) else { return Ok(()) };
    let live = turns.live_jobs().iter().any(|job| job.job == flight.job);
    match void(turns, &flight)?.filter(|_| live) {
        Some(error) => fail(turns, &flight, error),
        // A job that the layer ended has its end in [`follow`].
        None => turns.programs.flight = Some(flight),
    }
    Ok(())
}

/// Reports the run `flight`, whose word a worker computed, once it is known what came of the preview. The flight goes on
/// until then.
fn land(turns: &mut Turns, mut flight: Flight, waiting: Box<Waiting>) -> Result<Option<Flight>, String> {
    if turns.run_preview(flight.job).is_none() {
        flight.waiting = Some(waiting);
        return Ok(Some(flight));
    }
    let Waiting { ran, word } = *waiting;
    let end = turns.end_run(flight.job, Json::String(ran.output.clone()), &word);
    let (receipt, preview) = end.map_or((None, None), |end| (Some(end.receipt), Some(end.preview)));
    keep(turns, flight, *ran, Some(word.block), word.document, receipt, preview)?;
    Ok(None)
}

/// Reports the ended run to the layer, with its word when it has one. The result counts only when the layer took it. A run
/// with a long word goes on until its preview is there ([`land`]).
fn finish(
    turns: &mut Turns,
    flight: Flight,
    ran: Result<Box<Ran>, LayerError>,
) -> Result<Option<Flight>, String> {
    // A run that stood may have outlived the state that it read. What it shows is told as a value from before the change
    // ([`track`]), what it would do is refused, and its own limit or error stays its end.
    let shows = flight.stands.stood && ran.as_ref().map_or(true, |ran| ran.only_shows());
    let why = match shows {
        true => outdated(turns, &flight).or(flight.basis.beside(&Basis::of(turns)?, true)),
        false => void(turns, &flight)?,
    };
    let mut ran = match why.map_or(ran, Err) {
        Ok(ran) => ran,
        Err(error) => {
            fail(turns, &flight, error);
            return Ok(None);
        }
    };
    if shows && ran.withheld.is_none() {
        ran.withheld = flight.basis.changed(&Basis::of(turns)?, true);
    }
    if let Some(reader) = &turns.programs.reader {
        reader.keep_run(&ran.store);
    }
    let block =
        ran.offer.as_ref().and_then(|(_, digest)| String::from_utf8(ran.store.blocks.get(digest)?.clone()).ok());
    let value = Json::String(ran.output.clone());
    // Only a name that the script has now: it may have been saved since the activation, or closed.
    let name = flight.program.document.as_deref().and_then(|id| turns.services().document_name(id));
    let (receipt, preview) = match (&ran.offer, block.as_ref()) {
        (Some((letters, _)), Some(block)) => {
            let word = RunWord {
                command: flight.command.clone(),
                revision: flight.basis.revision.clone(),
                profile: flight.basis.profile,
                letters: letters.iter().map(|&letter| i64::from(letter)).collect(),
                block: block.clone(),
                document: name.clone(),
            };
            if turns.hand_run(flight.job, &word) {
                // Without a thread the preview is there already, and the run ends with it.
                return land(turns, flight, Box::new(Waiting { ran, word }));
            }
            let end = turns.finish_run(flight.job, value, word);
            end.map_or((None, None), |end| (Some(end.receipt), Some(end.preview)))
        }
        _ => (turns.report(flight.job, Ok(JobOutput::of(value))), None),
    };
    keep(turns, flight, *ran, block, name, receipt, preview)?;
    Ok(None)
}

/// Keeps what the reported run left: its end, with the reason when its word is no preview, and its result.
fn keep(
    turns: &mut Turns,
    mut flight: Flight,
    ran: Ran,
    block: Option<String>,
    name: Option<String>,
    receipt: Option<Receipt>,
    preview: Option<Result<u64, LayerError>>,
) -> Result<(), String> {
    if let Some(Status::Failed(error)) = receipt.map(|receipt| receipt.status) {
        turns.programs.ended(&flight, failure(&error), Some(error), None, Left::default());
        return Ok(());
    }
    let (preview, why) = match preview {
        Some(Ok(id)) => (Some(id), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, ran.withheld),
    };
    turns.programs.ended(&flight, "completed", why.clone(), ran.drawn, ran.left);
    // The panel shows the output from now on, whether its word is a preview or not.
    for (block, words) in ran.handed {
        turns.layer()?.run_handed_out(words, &block, name.clone());
    }
    let shown = turns.layer()?.preview().filter(|shown| Some(shown.id) == preview);
    let label = shown.and_then(|shown| shown.source.clone());
    let operations = ran.staged.as_ref().and_then(|staged| staged.get("operations")).cloned();
    turns.programs.staged = ran.staged.zip(flight.launch.take()).map(|(answer, launch)| {
        // One proposal waits: a newer run's takes its place, as its result does.
        Box::new(Staged { job: flight.job, command: std::mem::take(&mut flight.command), answer, launch })
    });
    if let Some(id) = preview {
        let mut proposed = std::mem::take(&mut turns.programs.proposed);
        let layer = turns.layer()?;
        let open = |id| {
            let state = layer.preview_state(id);
            matches!(state, Some(PreviewState::Building | PreviewState::Ready | PreviewState::Presented))
        };
        proposed.retain(|&id, _| open(id));
        let Installed { module, entry, document, text, .. } = &flight.program;
        let (row, filled) = (row_id(module, entry), flight.filled.clone());
        proposed.insert(id, Proposed { row, document: document.clone(), text: text.clone(), filled });
        turns.programs.proposed = proposed;
    }
    turns.programs.result = Some(Found {
        job: flight.job,
        program: flight.program.clone(),
        filled: flight.filled.clone(),
        basis: flight.basis.clone(),
        output: ran.output,
        word: ran.offer.map(|(word, _)| word).or(ran.word),
        block,
        stage: match (preview, &operations) {
            (Some(_), _) => Stage::Preview,
            (None, Some(_)) => Stage::Staged,
            (None, None) => Stage::Value,
        },
        preview,
        label,
        commit: None,
        operations,
        change: None,
        filter: None,
        why,
    });
    Ok(())
}

/// Hands the changes that the last completed run staged to the overlay, once, and keeps the number that it gives the run,
/// or why it takes none of them ([`overlay::completed`]). A run that asks for a filter leaves that filter instead, unless
/// the solve that it was asked in is over.
fn deliver(shell: &mut ShellHost) -> Result<(), Failure> {
    let Some(staged) = shell.turns()?.programs.staged.take() else { return Ok(()) };
    let Staged { job, command, answer, launch } = *staged;
    let taken = overlay::asked(shell, &answer, launch.clone());
    let turns = shell.turns()?;
    let begun = turns.layer().map_err(|e| (M6H_E_HOST, e))?.beginnings();
    let programs = &mut turns.programs;
    let result = programs.result.as_mut().filter(|result| result.job == job);
    let taken = match taken {
        Ok(Asked::Filter(_)) if result.as_ref().is_some_and(|result| result.basis.begun != begun) => Err(filter_over()),
        taken => taken.map_err(|(_, reason)| LayerError::new(code::REVISION_CHANGED, reason)),
    };
    if let Err(why) = &taken {
        programs.ends.refused(job, why);
    }
    if let Some(result) = result {
        match taken {
            Ok(Asked::Changes(run)) => result.change = Some(run),
            Ok(Asked::Filter(ask)) => result.filter = Some(Box::new(Wanted { ask, launch, command })),
            Err(why) => (result.stage, result.why) = (Stage::Void, Some(why)),
        }
    }
    Ok(())
}

/// The status of a run that ended with `error`: void when what it stood on changed.
fn failure(error: &LayerError) -> &'static str {
    if error.code == code::REVISION_CHANGED {
        "void"
    } else {
        "failed"
    }
}

/// Follows the last result to its preview's commit. Before that, a change of what the run stood on voids it. The drawing
/// that the panel shows is followed too.
fn track(turns: &mut Turns) -> Result<(), String> {
    let now = Basis::of(turns)?;
    turns.programs.views.follow(&now);
    let Some(mut result) = turns.programs.result.take() else { return Ok(()) };
    let layer = turns.layer()?;
    let asked_here = result.filter.as_deref().is_none_or(|wanted| wanted.launch.stands(layer));
    let asked_here = asked_here && result.basis.begun == now.begun;
    if let (Stage::Preview, Some(id)) = (result.stage, result.preview) {
        match layer.preview_state(id) {
            Some(PreviewState::Committed) => {
                // The head is the commit's event unless another step followed it in the same batch of keys.
                let revision = layer.revision();
                result.commit = (revision.state == result.basis.revision.state + 1).then(|| revision.head.clone());
                result.stage = Stage::Committed;
            }
            Some(PreviewState::Building | PreviewState::Ready | PreviewState::Presented) => {}
            // The solver ended the preview without a commit, or another one took its place.
            _ => (result.preview, result.stage) = (None, Stage::Value),
        }
    }
    if matches!(result.stage, Stage::Value | Stage::Preview) {
        // The document may change while the preview is open: the preview names the version that ran, and says when it is not
        // the script's text any more ([`Programs::preview_marks`]).
        if let Some(why) = result.basis.changed(&now, result.stage == Stage::Value) {
            result.why = Some(why);
            result.stage = Stage::Void;
        }
    }
    if result.filter.is_some() {
        let ran = &result.program;
        let now = turns.programs.installed.get(&row_id(&ran.module, &ran.entry));
        let same = |now: &Installed| (&now.closure, &now.reference) == (&ran.closure, &ran.reference);
        if !asked_here || !now.is_some_and(same) {
            (result.filter, result.stage, result.why) = (None, Stage::Void, Some(filter_over()));
        }
    }
    turns.programs.result = Some(result);
    Ok(())
}

/// Takes the next program job whose program is installed here (`ours`), or the next other one. The jobs that it meets on
/// the way wait in [`Programs::taken`]; the end of one that the layer ended there is reported, as a run's is.
pub(crate) fn take(turns: &mut Turns, ours: bool) -> Option<ProgramJob> {
    let live: BTreeSet<u64> = turns.live_jobs().iter().map(|job| job.job).collect();
    let (waiting, over): (VecDeque<_>, VecDeque<_>) =
        turns.programs.taken.drain(..).partition(|job: &ProgramJob| live.contains(&job.job));
    turns.programs.taken = waiting;
    for job in over {
        turns.finish_job(job.job, Err(cancelled()));
    }
    let counts = turns.typed_counts();
    loop {
        let programs = &mut turns.programs;
        let installed = |job: &ProgramJob| programs.installed.contains_key(&job.row) == ours;
        if let Some(at) = programs.taken.iter().position(installed) {
            return programs.taken.remove(at);
        }
        let job = turns.layer().ok()?.take_program_job_where(|job| !counts.contains(&job.job))?;
        turns.programs.taken.push_back(job);
    }
}

/// Starts the waiting job of an installed program, if there is one.
fn start(turns: &mut Turns) -> Result<(), String> {
    let installed = |row: &Option<String>| row.as_ref().is_some_and(|row| turns.programs.installed.contains_key(row));
    let taken = |id: u64| turns.programs.taken.iter().any(|job| job.job == id);
    if !turns.live_jobs().iter().any(|job| (!job.running || taken(job.job)) && installed(&job.row)) {
        return Ok(());
    }
    // The layer says which job is next, and that one runs, with its own request.
    let Some(job) = take(turns, true) else { return Ok(()) };
    let request = turns.live_jobs().into_iter().find(|row| row.job == job.job).map(|row| row.request);
    let (row, part) = (job.row.clone(), turns.programs.part(&job.row));
    let program = turns.programs.installed.get(&row).cloned();
    let document = program.as_ref().and_then(|program| program.document.as_deref());
    let script = document.and_then(|id| turns.services().document_name(id));
    let (mut filled, mut control) = (Filled::new(), false);
    let started = ready(turns, &job).and_then(|program| {
        // A script that has to ask first runs nothing yet.
        let Some(taken) = turns.programs.inputs.of_run(job.job, &row, &program) else { return Ok(None) };
        (filled, control) = (inputs::named(&program.wants, &taken.values), taken.control);
        launch(turns, &job, program, taken, request.unwrap_or_default(), script.clone()).map(Some)
    });
    let (status, error) = match started {
        Ok(Some(flight)) => {
            turns.programs.flight = Some(flight);
            ("running", None)
        }
        Ok(None) => {
            let asked = turns.programs.inputs.asked().unwrap_or_default();
            turns.finish_job(job.job, Ok(text(asked)));
            ("asks", None)
        }
        Err(error) => {
            turns.finish_job(job.job, Err(error.clone()));
            turns.programs.views.failed(&row, &error);
            let (left, why) = (Left::default(), Some(error.clone()));
            let given = filled.clone();
            let end = program.map(|program| RunEnd {
                job: job.job,
                program,
                script,
                filled: given,
                control,
                shares: [0; 2],
                status: "failed",
                left,
                why,
            });
            end.into_iter().for_each(|end| turns.programs.ends.push(end));
            ("failed", Some(error))
        }
    };
    turns.programs.views.changed();
    turns.programs.run = Some(Run { job: job.job, row, filled, status, error, part, stopped: false });
    Ok(())
}

/// What the session gives for a start of the runtime's child: its binary, and the session's proof of the kernel check.
/// A run with Jumble off that reads the setup table gets it too.
struct Given {
    program: PathBuf,
    gate: overlay::Gate,
    setups: Option<Arc<Setups>>,
    deadline: Duration,
    /// Whether the turning of a control started the run, which then may only read.
    control: bool,
}

/// Starts the runtime's child for a run, the first one and each one after a child that ended: the only place that starts
/// a child for a program, since [`Runtime::start_only_by_hand`] keeps a run from starting one. The binary's bytes are
/// checked first, so a packaged program runs only the runtime that it was built with, whatever path the panel names.
fn ensure_runtime(runtime: &mut Runtime, given: &Given) -> Result<(), Fault> {
    crate::ensure_runtime(runtime, &given.program, &given.gate)
}

fn runtime_at(program: &Path, deadline: Duration) -> Runtime {
    let mut runtime = Runtime::new(Config { start_timeout: deadline, ..Config::new(program) });
    runtime.start_only_by_hand();
    runtime
}

/// The program of `job`, when it may run in this session.
fn ready(turns: &Turns, job: &ProgramJob) -> Result<Installed, LayerError> {
    let (session_identity, _) = session_context(turns)?;
    let jumbled = job.revision.mode == JUMBLE_ON_MODE;
    if !jumbled && (job.revision.identity != FULL_MODEL_ID || job.revision.mode != MODE) {
        let detail = format!(
            "the session is model `{}` in mode `{}`, which matches neither 600-cell-Full nor Jumble on (LG5.5, KN1.4)",
            job.revision.identity, job.revision.mode
        );
        return Err(LayerError::new(IDENTITY_MISMATCH, detail));
    }
    let program = turns.programs.installed.get(&job.row).cloned();
    let program = program.ok_or_else(|| LayerError::new(MODULE_NOT_CHECKED, "the row's program is not installed"))?;
    if let Some(field) = session_identity.differing(&program.identity) {
        let detail = format!(
            "the script `{}` was checked for `{}`, not the open `{}` solve (`{field}` differs); check and activate it again",
            program.module,
            puzzle_name(&program.identity),
            puzzle_name(&session_identity),
        );
        return Err(LayerError::new(IDENTITY_MISMATCH, detail));
    }
    if let Some(why) = program.unagreed(&turns.programs.bench.permits()) {
        return Err(why);
    }
    if let Some(why) = program.outdated(&turns.programs.bench.stands(), MODULE_NOT_CHECKED) {
        return Err(why);
    }
    if jumbled && inputs::needs_jumble_off(&program.wants) {
        return Err(LayerError::new(code::ARGUMENT_FORM, "a script that waits for a click runs with Jumble off"));
    }
    if let Some(why) = &program.unfilled {
        return Err(LayerError::new(code::ARGUMENT_FORM, why.clone()));
    }
    Ok(program)
}

/// Binds `job` to the active version of its `program` and starts its thread, with the inputs `taken` from the solver.
fn launch(
    turns: &mut Turns,
    job: &ProgramJob,
    program: Installed,
    taken: Taken,
    request: String,
    script: Option<String>,
) -> Result<Flight, LayerError> {
    let closed = |detail: String| LayerError::new(RUNTIME_LOST, detail);
    let (session_identity, _) = session_context(turns)?;
    let jumbled_mode = job.revision.mode == JUMBLE_ON_MODE;
    let binding = bind_job(turns.programs.modules.of(&session_identity), job)?;
    let path = turns.programs.runtime.clone().ok_or_else(|| closed("no runtime is loaded".to_owned()))?;
    look(turns, &program);
    let mut basis = Basis::of(turns).map_err(closed)?;
    if let Some(why) = run_is_stale(&job.revision, &basis.revision) {
        return Err(why);
    }
    basis.script.clone_from(&program.document);
    let jumbled_copy = if jumbled_mode {
        let (exact, derived) = turns
            .jumbled_snapshot()
            .ok_or_else(|| LayerError::new(IDENTITY_MISMATCH, "the jumbled solve has no pose snapshot"))?;
        let menu = derived
            .state()
            .menu()
            .ok_or_else(|| LayerError::new(IDENTITY_MISMATCH, "a jumbled script run requires a pinned menu"))?;
        let alphabet =
            JumbleAlphabet::of(&exact, menu).map_err(|e| LayerError::new(IDENTITY_MISMATCH, e.to_string()))?;
        let menu = alphabet.pinned().map_err(|e| LayerError::new(IDENTITY_MISMATCH, e.to_string()))?;
        Some((JumbledCopy { exact, derived, alphabet }, menu))
    } else {
        None
    };
    let layer = turns.layer().map_err(closed)?;
    let launch = (!jumbled_mode).then(|| overlay::Launch::of(layer, &program.reference));
    let (jumbled, menu) = match jumbled_copy {
        Some((copy, menu)) => (Some(copy), Some(menu)),
        None => (None, None),
    };
    let copy = Copied::of(layer, jumbled);
    if !jumbled_mode && program.reads_choices {
        kernel_rows::check_picked(&copy.choices)?;
    }
    let args = match &program.takes {
        Some(_) => vec![turns.programs.views.input(job.job, &program.closure, &basis)?],
        None => taken.values.iter().map(|&value| Value::int(value)).collect(),
    };
    if !program.reads_choices {
        basis.choices = None;
    }
    // Nothing refuses the run from here on: a refused one leaves the idle runtime to the next.
    let runtime = turns.programs.idle.take().unwrap_or_else(|| runtime_at(&path, turns.programs.deadline));
    let setups = (!jumbled_mode && program.reads_setups).then(|| turns.programs.bench.lock().setups.clone());
    let (gate, deadline, control) = (turns.gate().clone(), turns.programs.deadline, taken.control);
    let given = Given { program: path.clone(), gate, setups, deadline, control };
    let easel = turns.programs.views.easel();
    let mut run = ModuleRun::of_job(job, args, session_identity);
    run.menu = menu;
    let (outbox, messages) = mpsc::channel();
    let stop = Arc::new(Stop::default());
    stop.lock().halter = Some(runtime.halter());
    let (halt, budget) = (stop.clone(), job.budget);
    let published = Arc::new(AtomicBool::new(false));
    let pad = Pad::new(published.clone());
    let bench = turns.programs.bench.clone();
    let past = bench.past();
    let (consents, leans) = (bench.permits(), program.leans.clone());
    // The solver agreed to a script, and not to what its file may have by now.
    let file = program.document.clone().filter(|_| consents.script(&leans).is_some());
    let mut file = file.zip(turns.services().beside());
    // The run begins once the unsaved texts stand in the solve's folder, and waits for that on its own thread.
    let texts = turns.services().texts().map(|texts| (texts.ask(), texts));
    let work = move || {
        if let Some((asked, texts)) = texts {
            texts.wait(asked, TEXTS_FIRST);
        }
        let mut runtime = runtime;
        let ran = catch_unwind(AssertUnwindSafe(|| {
            // Where the file has another text, the next frame ends the consent.
            if let Some(why) = consents.on_disk(&leans, file.as_mut()) {
                return Err(LayerError::new(NOT_GRANTED, why));
            }
            execute(&binding, &run, budget, &copy, &mut runtime, &given, &halt, &outbox, easel.as_ref(), pad)
        }))
        .unwrap_or_else(|_| Err(LayerError::new(RUNTIME_LOST, "the run panicked")));
        // Under the lock: a stop meets the run either before its end, and then the runtime ends here, or after its
        // message is sent.
        let mut held = halt.lock();
        held.ended = true;
        let asked = halt.asked();
        let (kept, stopped) = if asked { (None, Some(runtime)) } else { (Some(runtime), None) };
        let ran = if asked { Err(cancelled()) } else { ran.map(Box::new) };
        let _ = outbox.send(Message::End(End { runtime: kept, ran }));
        drop(held);
        drop(stopped);
        drop(past);
    };
    let thread = thread::Builder::new()
        .name("c600 program run".to_owned())
        .spawn(work)
        .map_err(|error| closed(format!("the run's thread did not start: {error}")))?;
    bench.hold(Some(stop.clone()), thread);
    bench.ran(&program.text, &program.came, program.document.as_deref(), turns.services());
    let (job, command) = (job.job, job.command.clone());
    let filled = inputs::named(&program.wants, &taken.values);
    let over = false;
    Ok(Flight {
        job,
        command,
        request,
        program,
        script,
        filled,
        control,
        basis,
        path,
        launch,
        over,
        refused: None,
        stopped: false,
        waiting: None,
        stands: Box::default(),
        messages,
        published,
        stop,
        bench,
    })
}

/// How a run is stopped from outside its thread.
#[derive(Default)]
struct Stop {
    /// Whether a stop was asked for. Shared with slow jumble observations so cancellation interrupts them off-thread.
    asked: Arc<AtomicBool>,
    /// The shares of steps and of time that the solver gave the run: its record of them.
    steps: AtomicU64,
    time: AtomicU64,
    held: Mutex<Stopping>,
}

#[derive(Default)]
struct Stopping {
    ended: bool,
    /// Ends the runtime for good, also while its child starts.
    halter: Option<Halter>,
    /// Interrupts the run; there once the child runs.
    canceller: Option<Canceller>,
    /// The thread that a stop started ([`Stop::ask`]).
    thread: Option<JoinHandle<()>>,
}

impl Stop {
    fn lock(&self) -> MutexGuard<'_, Stopping> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }

    fn shares(&self) -> [u64; 2] {
        [&self.steps, &self.time].map(|given| given.load(Ordering::SeqCst))
    }

    fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.asked)
    }

    /// Whether no thread of a stop runs.
    fn finished(&self) -> bool {
        self.lock().thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Interrupts the run (KN7.9), and ends its runtime when it has not stopped after [`CANCEL_GRACE`], whether its child
    /// still starts or runs. A thread of its own does both, so the caller never waits.
    fn ask(self: &Arc<Stop>) {
        if self.asked.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut held = self.lock();
        if held.ended {
            return;
        }
        let stop = self.clone();
        let work = move || {
            let mut waited = Duration::ZERO;
            while waited < CANCEL_GRACE {
                {
                    let held = stop.lock();
                    if held.ended {
                        return;
                    }
                    if let Some(canceller) = &held.canceller {
                        canceller.cancel(Interruption::ByUser);
                    }
                }
                thread::sleep(CANCEL_STEP);
                waited += CANCEL_STEP;
            }
            stop.now();
        };
        // Without a thread, the run's deadline ends it.
        held.thread = thread::Builder::new().name("c600 program stop".to_owned()).spawn(work).ok();
    }

    /// Ends the run's runtime now, and waits until its process has exited. Under the lock, so never after the run ended and
    /// handed its runtime on.
    fn now(&self) {
        self.asked.store(true, Ordering::SeqCst);
        let held = self.lock();
        if let Some(halter) = held.halter.as_ref().filter(|_| !held.ended) {
            halter.halt();
        }
    }
}

/// One immutable copy of a jumbled head for a single run, dropped as soon as the run's worker exits.
struct JumbledCopy {
    exact: Arc<Exact>,
    derived: JumbleDerived,
    /// The letters of the solve's menu.
    alphabet: JumbleAlphabet,
}

/// What a run reads of the session, copied when it starts.
struct Copied {
    kernel: Arc<Kernel>,
    choices: Choices,
    revision: Revision,
    state: Snapshot,
    witnessed: bool,
    locks: Locks,
    jumbled: Option<JumbledCopy>,
}

impl Copied {
    fn of<S: c600_command::Store>(layer: &CommandLayer<S>, jumbled: Option<JumbledCopy>) -> Self {
        Self {
            kernel: layer.kernel().clone(),
            choices: layer.choices(),
            revision: layer.revision().clone(),
            state: layer.snapshot().clone(),
            witnessed: layer.full_head_witnessed(),
            locks: layer.locks(),
            jumbled,
        }
    }

    fn bridge<'a>(&'a self, layer: &'a mut CommandLayer, run: &str) -> Bridge<'a> {
        Bridge::new(layer, run).with_choices(&self.choices)
    }

    /// A layer of its own at the copied state under the copied locks, with nothing of the session's store.
    fn layer(&self) -> CommandLayer {
        let (kernel, session) = (self.kernel.clone(), &self.revision.session);
        CommandLayer::of_copy(kernel, Table::h08(), session, self.state.clone(), self.locks.clone())
    }
}

/// The run's engine side: the bridge on the reading copy, except for what the copy cannot answer. A proposal goes no
/// further than here: its word and block wait in the run's boundary for the frame thread, and so do the changes of the
/// shell that it publishes.
struct Desk<'a> {
    bridge: Bridge<'a>,
    changes: Collector,
    pad: Pad,
    copied: &'a Copied,
    frame: &'a Sender<Message>,
    stop: &'a Stop,
    /// The run's step budget.
    steps: u128,
    proposed: bool,
    /// Whether the turning of a control started the run: it proposes nothing then.
    control: bool,
}

impl Host for Desk<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        if needs_jumble_on(request) {
            return Err(MENU_WORD_NEEDS_JUMBLE_ON);
        }
        self.bridge.tariff(request)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::Propose { target, .. } if *target != PREVIEW_ROW => Err(NOT_GRANTED),
            Request::Propose { .. } | Request::ProposeMenu { .. } if self.control => {
                self.proposed = true;
                Err(NOT_GRANTED)
            }
            // One run gives one preview: the first proposal stands (KN5.12).
            Request::Propose { .. } if self.proposed => Err(code::LANE_FULL),
            Request::Propose { .. } => {
                self.proposed = true;
                Ok(Value::receipt(vec![("status", Value::tag("accepted"))]))
            }
            Request::SnapshotWith { query, arg, ty } if *query == JOURNAL_ROW => {
                ask_journal(self.frame, self.stop, arg, ty)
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
            req if needs_jumble_on(req) => Err(MENU_WORD_NEEDS_JUMBLE_ON),
            _ => self.bridge.perform(request),
        }
    }

    fn sink(
        &mut self,
        sink: &Sink,
        value: &Value,
        bytes: &[u8],
        site: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        if matches!(sink, Sink::View) && Pad::takes(value) {
            return self.pad.keep(value, bytes, site);
        }
        let kept = self.changes.sink(sink, bytes);
        if let (Sink::View, Err(code), true) = (sink, kept, self.changes.is_empty()) {
            self.pad.stray(value, bytes, code);
        }
        kept
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        self.bridge.declared(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        ask_share(self.frame, self.stop, limit, self.steps, given)
    }
}

fn ask_journal(frame: &Sender<Message>, stop: &Stop, arg: &[u8], ty: &QTy) -> Result<Value, &'static str> {
    let (answer, answered) = mpsc::channel();
    let read = Message::Journal { arg: arg.to_vec(), ty: ty.clone(), answer };
    frame.send(read).map_err(|_| RUNTIME_LOST)?;
    loop {
        match answered.recv_timeout(CANCEL_STEP) {
            Ok(answer) => return answer,
            Err(RecvTimeoutError::Timeout) if !stop.asked() => {}
            Err(_) => return Err(RUNTIME_LOST),
        }
    }
}

/// Has the run stand at `limit` until the solver gives it another share, or the run is stopped: whether it gets one. The
/// answer comes from a press alone ([`give_share`]); no time passes for the run, and nothing answers for the solver.
fn ask_share(frame: &Sender<Message>, stop: &Stop, limit: Limit, steps: u128, given: u64) -> bool {
    let (answer, answered) = mpsc::channel();
    let question = Question { words: why::may_take(limit, steps, given), limit, answer };
    let mut stands = frame.send(Message::Stands(question)).is_ok();
    while stands {
        match answered.recv_timeout(CANCEL_STEP) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) => stands = !stop.asked(),
            Err(RecvTimeoutError::Disconnected) => stands = false,
        }
    }
    false
}

/// The engine side for a Jumble-on run: serves the rows of `c600_jumble_tool::rows::Rows` on one immutable copy and
/// `journal` via the frame thread; refuses Full-only rows, proposals, workspace writes and non-drawing view records.
struct JumbleDesk<'a> {
    rows: JumbleRows<'a>,
    pad: Pad,
    frame: &'a Sender<Message>,
    stop: &'a Stop,
    /// The run's step budget.
    steps: u128,
    refused_action: bool,
}

/// Whether `request` is a read of the jumbled puzzle, which a run with Jumble off has no state for. Its refusal names
/// Jumble, as the other way round ([`is_full_only`]). The two rows of `Rows` that both puzzles serve are none.
fn needs_jumble_on(request: &Request) -> bool {
    let of_jumble = |query: &str| {
        c600_jumble_tool::rows::ROWS.iter().any(|(row, _)| *row == query)
            && ![kernel_rows::REPLAY, kernel_rows::PROTECTION].contains(&query)
    };
    match request {
        Request::Snapshot { query, .. } | Request::SnapshotWith { query, .. } => of_jumble(query),
        Request::Kernel { op: KernelOp::Snapshot(IrPuzzle::Jumbling), .. } => true,
        _ => false,
    }
}

fn is_full_only(request: &Request) -> bool {
    match request {
        Request::SnapshotWith { query, .. } => FULL_ONLY_ROWS.contains(query),
        Request::Kernel { op: KernelOp::Snapshot(IrPuzzle::Full), .. } => true,
        _ => false,
    }
}

impl Host for JumbleDesk<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match request {
            Request::Propose { .. } | Request::ProposeMenu { .. } => Err(NOT_GRANTED),
            Request::SnapshotWith { query, arg, ty } if *query == JOURNAL_ROW => {
                kernel_rows::journal_read_tariff(arg, ty)
            }
            req if is_full_only(req) => Err(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF),
            _ => self.rows.tariff(request),
        }
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::Propose { .. } | Request::ProposeMenu { .. } => {
                self.refused_action = true;
                Err(NOT_GRANTED)
            }
            Request::SnapshotWith { query, arg, ty } if *query == JOURNAL_ROW => {
                ask_journal(self.frame, self.stop, arg, ty)
            }
            req if is_full_only(req) => Err(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF),
            _ => self.rows.perform(request),
        }
    }

    fn sink(
        &mut self,
        sink: &Sink,
        value: &Value,
        bytes: &[u8],
        site: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        if matches!(sink, Sink::View) && Pad::takes(value) {
            return self.pad.keep(value, bytes, site);
        }
        if matches!(sink, Sink::View) {
            self.pad.stray(value, bytes, NOT_GRANTED);
        }
        self.refused_action = true;
        Err(NOT_GRANTED)
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        self.rows.declared(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        ask_share(self.frame, self.stop, limit, self.steps, given)
    }
}

fn has_word(value: &Value) -> bool {
    let mut pending = vec![value];
    while let Some(v) = pending.pop() {
        match v {
            Value::Word(_) | Value::MenuWord(_) => return true,
            Value::List(items) | Value::Set(items) | Value::Map(items) => pending.extend(items.items().iter()),
            Value::Record(record) => pending.extend(record.fields().iter().map(|(_, v)| v)),
            Value::Sum(sum) => pending.extend(sum.payload().iter()),
            _ => {}
        }
    }
    false
}

/// Why a word that comes from a read of the state is no preview (LG3.13, BND.39; OV-9).
/// `foreign` is a module that the tool uses and that is neither its own nor built in.
fn kept_apart(foreign: Option<&str>) -> String {
    let (why, only) = match foreign {
        Some(module) => {
            let why = format!("and the tool uses module `{module}`, which is neither your own nor built in");
            (why, "a tool without that module may do both")
        }
        None => ("by a tool that is not your own".to_owned(), "a tool that you write yourself may do both"),
    };
    format!("this word comes from a read of the state {why}, so it is no preview: {only}")
}

/// Whether a function that `binding` runs may take a word's trace key, so that the run pins the relation of the puzzle:
/// which turns share no piece and may change places. The relation is of the model alone, and a key says of a word that
/// the program has what it is under it; no word comes from it. A run without a key takes nothing of it along.
fn takes_keys(binding: &Binding) -> bool {
    let functions = binding.closure().program.modules.iter().flat_map(|module| &module.functions);
    let mut open: Vec<&Expr> = functions.map(|function| &function.body).collect();
    while let Some(one) = open.pop() {
        if matches!(one, Expr::Prim { op: Prim::TraceKey, .. }) {
            return true;
        }
        open.extend(one.children());
    }
    false
}

/// The end of a run whose relation could not be built.
fn no_relation(why: impl std::fmt::Display) -> LayerError {
    LayerError::new(KEY_CONTRACT_MISMATCH, why.to_string())
}

/// Runs the bound entry in the runtime's process, on the run's own thread.
#[allow(clippy::too_many_arguments)]
fn execute(
    binding: &Binding,
    run: &ModuleRun,
    budget: Budget,
    copied: &Copied,
    runtime: &mut Runtime,
    given: &Given,
    stop: &Stop,
    frame: &Sender<Message>,
    easel: Option<&Easel>,
    pad: Pad,
) -> Result<Ran, LayerError> {
    if let Some(jumbled) = &copied.jumbled {
        return execute_jumbled(binding, run, copied, jumbled, runtime, given, stop, frame, easel, pad);
    }
    let mut layer = copied.layer();
    // Without the table the bridge refuses the read, and the run's end says why.
    let (setups, unread) = match given.setups.as_ref().map(|setups| setups.table()) {
        Some(Ok(table)) => (Some(table), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    let bridge = copied.bridge(&mut layer, &run.run).with_setups(setups).with_budget(budget);
    let control = given.control;
    let desk = Desk {
        bridge,
        changes: Collector::default(),
        pad,
        copied,
        frame,
        stop,
        steps: run.limits.steps,
        proposed: false,
        control,
    };
    let mut desk = Watched::new(desk);
    let mut store = RunStore::default();
    let started = ensure_runtime(runtime, given);
    if stop.asked() {
        return Err(cancelled());
    }
    // A stop from here on finds it at its next step.
    stop.lock().canceller = runtime.canceller();
    started.map_err(|fault| stopped(Cause::Lost(fault), stop))?;
    let relation = takes_keys(binding).then(|| full_relation(&copied.kernel)).transpose().map_err(no_relation)?;
    let options = JobOptions { record: false, menu: run.menu.clone(), relation, ..JobOptions::new(run.limits) };
    let job =
        BoundJob::new(binding, run.args.clone(), options).map_err(|refused| stopped(Cause::Refused(refused), stop))?;
    let context = RunContext {
        session: &run.session,
        menu: run.menu.as_ref(),
        run: &run.run,
        base: &run.base,
        inputs: run.inputs.clone(),
        pins: binding.pins(),
    };
    let ended = binding.run_with(context, &mut desk, &mut store, |host| {
        let ran = match runtime.run_bound(&job, host, Some(given.deadline)) {
            Ok(Ended::Ran(run)) => run,
            Ok(Ended::Refused(refused)) => return Err(Cause::Refused(refused)),
            Err(fault) => return Err(Cause::Lost(fault)),
        };
        // A returned word gets its block, and the policy's answer, from the boundary that a proposed one gets it from.
        if let (Some(_), Some(Value::Word(word)), false) = (&ran.output, &ran.value, control) {
            let _ = host.perform(&Request::Propose { word, target: PREVIEW_ROW, request: &[] });
        }
        Ok(ran)
    });
    let bound = ended.map_err(|halt| match halt {
        Halt::Refused(refusal) => LayerError::new(refusal.code, refusal.detail),
        Halt::Executor(halted) => stopped(halted.cause, stop),
    })?;
    let (ran, shown, end, apart) =
        (bound.outcome.run, bound.outcome.shell, bound.outcome.block, bound.outcome.separated);
    let (mut desk, met) = desk.ended(&ran.summary);
    let more = desk.proposed || !shown.is_empty() || !desk.changes.is_empty() || !store.records.is_empty();
    if control && (more || ran.value.as_ref().is_some_and(has_word)) {
        return Err(LayerError::new(NOT_GRANTED, CONTROL_ONLY_READS));
    }
    if let Some(refusal) = desk.pad.refusal() {
        return Err(refusal);
    }
    let Some(output) = ran.output else {
        let error = why::left_nothing(&ran.summary, met.as_ref(), run.limits, binding.module(), &binding.sources());
        let setups = error.code == NOT_GRANTED && met == Some(Met::Read(kernel_rows::SETUPS.to_owned()));
        return Err(match unread.filter(|_| setups) {
            Some(why) => LayerError::new(NOT_GRANTED, format!("the setup table could not be read: {why}")),
            None => error,
        });
    };
    let staged = std::mem::take(&mut desk.changes).finish(binding, &output)?;
    let approval = binding.approval();
    let class = approval.entry.author;
    if matches!(class, Author::Imported | Author::Unknown) && approval.admitted.separation.reads_state {
        let detail = format!(
            "a tool of class `{}` that read the state publishes nothing in a solving session (OV-5)",
            class.name()
        );
        return Err(LayerError::new(NOT_GRANTED, detail));
    }
    let pad = std::mem::take(&mut desk.pad);
    let drawn = if pad.is_empty() {
        None
    } else {
        let alone = staged.is_none() && shown.is_empty() && !desk.proposed;
        draw(binding, easel, pad, alone && output.trim_ascii() == b"null", copied, stop)?
    };
    let word = match &ran.value {
        Some(Value::Word(letters)) => Some(letters.to_vec()),
        _ => None,
    };
    let offer = shown.iter().find(|shown| matches!(shown.answer, Answer::Previewed(_)));
    let offer = offer.map(|shown| (shown.word.clone(), shown.block));
    let refusal = shown.iter().find_map(|shown| match &shown.answer {
        Answer::Refused(refusal) => {
            let foreign = approval.admitted.foreign.as_deref();
            let detail = if apart.contains(&shown.id) { kept_apart(foreign) } else { refusal.detail.clone() };
            Some((shown, LayerError::new(refusal.code, detail)))
        }
        Answer::Previewed(_) => None,
    });
    let withheld = match (&offer, refusal) {
        (None, Some((shown, error))) if word.as_ref() == Some(&shown.word) => Some(error),
        // The program proposed a word and the boundary refused it: that is the run's end, with the reason.
        (None, Some((_, error))) => return Err(error),
        _ => None,
    };
    // A proposed word has the block of its moment, and any other word of the output the one of the run's end.
    let proposed = shown.iter().filter(|shown| shown.menu.is_none());
    let proposed: Vec<_> =
        proposed.filter_map(|shown| Some((store.blocks.get(&shown.block)?.clone(), literal(&shown.word)))).collect();
    let mut words = ran.value.as_ref().map(words_in).unwrap_or_default();
    words.retain(|word| proposed.iter().all(|(_, proposed)| proposed != word));
    let groups = [(end, words)].into_iter().chain(proposed.into_iter().map(|(block, word)| (block, vec![word])));
    let handed = groups.filter(|(_, words)| !words.is_empty());
    let handed = handed.filter_map(|(block, words)| Some((String::from_utf8(block).ok()?, words))).collect();
    let output = String::from_utf8_lossy(&output).into_owned();
    let left = Left::of(&output);
    Ok(Ran { output, left, word, offer, withheld, staged, handed, drawn, store })
}

/// Runs the bound entry on an immutable Jumble-on copy in the runtime's child process.
#[allow(clippy::too_many_arguments)]
fn execute_jumbled(
    binding: &Binding,
    run: &ModuleRun,
    copied: &Copied,
    jumbled: &JumbledCopy,
    runtime: &mut Runtime,
    given: &Given,
    stop: &Stop,
    frame: &Sender<Message>,
    easel: Option<&Easel>,
    pad: Pad,
) -> Result<Ran, LayerError> {
    if binding.approval().admitted.separation.prepares_previews {
        return Err(LayerError::new(NOT_GRANTED, JUMBLE_OBSERVE_ONLY));
    }
    let rows = JumbleRows::on_copy(&jumbled.exact, &jumbled.derived, &copied.revision, copied.locks.clone())
        .with_cancel(stop.flag());
    let mut desk = Watched::new(JumbleDesk { rows, pad, frame, stop, steps: run.limits.steps, refused_action: false });
    let mut store = RunStore::default();
    let started = ensure_runtime(runtime, given);
    if stop.asked() {
        return Err(cancelled());
    }
    stop.lock().canceller = runtime.canceller();
    started.map_err(|fault| stopped(Cause::Lost(fault), stop))?;
    let relation = takes_keys(binding).then(|| locality::relation(&jumbled.exact, &jumbled.alphabet));
    let relation = relation.transpose().map_err(no_relation)?;
    let options = JobOptions { record: false, menu: run.menu.clone(), relation, ..JobOptions::new(run.limits) };
    let job =
        BoundJob::new(binding, run.args.clone(), options).map_err(|refused| stopped(Cause::Refused(refused), stop))?;
    let context = RunContext {
        session: &run.session,
        menu: run.menu.as_ref(),
        run: &run.run,
        base: &run.base,
        inputs: run.inputs.clone(),
        pins: binding.pins(),
    };
    let ended = binding.run_with(context, &mut desk, &mut store, |host| {
        match runtime.run_bound(&job, host, Some(given.deadline)) {
            Ok(Ended::Ran(run)) => Ok(run),
            Ok(Ended::Refused(refused)) => Err(Cause::Refused(refused)),
            Err(fault) => Err(Cause::Lost(fault)),
        }
    });
    let bound = ended.map_err(|halt| match halt {
        Halt::Refused(refusal) => LayerError::new(refusal.code, refusal.detail),
        Halt::Executor(halted) => stopped(halted.cause, stop),
    })?;
    let (ran, shown) = (bound.outcome.run, bound.outcome.shell);
    let (mut desk, met) = desk.ended(&ran.summary);
    if let Some(refusal) = desk.pad.refusal() {
        return Err(refusal);
    }
    if desk.refused_action || !shown.is_empty() || !store.records.is_empty() {
        return Err(LayerError::new(NOT_GRANTED, JUMBLE_OBSERVE_ONLY));
    }
    let Some(output) = ran.output else {
        return Err(why::left_nothing(&ran.summary, met.as_ref(), run.limits, binding.module(), &binding.sources()));
    };
    if ran.value.as_ref().is_some_and(has_word) {
        return Err(LayerError::new(NOT_GRANTED, JUMBLE_OBSERVE_ONLY));
    }
    let approval = binding.approval();
    let class = approval.entry.author;
    if matches!(class, Author::Imported | Author::Unknown) && approval.admitted.separation.reads_state {
        let detail = format!(
            "a tool of class `{}` that read the state publishes nothing in a solving session (OV-5)",
            class.name()
        );
        return Err(LayerError::new(NOT_GRANTED, detail));
    }
    let pad = std::mem::take(&mut desk.pad);
    let drawn =
        if pad.is_empty() { None } else { draw(binding, easel, pad, output.trim_ascii() == b"null", copied, stop)? };
    let output = String::from_utf8_lossy(&output).into_owned();
    let left = Left::of(&output);
    Ok(Ran { output, left, word: None, offer: None, withheld: None, staged: None, handed: Vec::new(), drawn, store })
}

/// The view that a completed run of `binding` published, checked and built on the run's thread. `alone` says that the run
/// did nothing else: it returned nothing, proposed nothing and changed nothing of the shell. A run of another author's script
/// that read the state does not come here (OV-5), and none begins without the solver's consent ([`Installed::unagreed`]).
fn draw(
    binding: &Binding,
    easel: Option<&Easel>,
    pad: Pad,
    alone: bool,
    copied: &Copied,
    stop: &Stop,
) -> Result<Option<Drawn>, LayerError> {
    let author = binding.approval().entry.author;
    if matches!(author, Author::Unknown | Author::BuiltIn) {
        return Err(LayerError::new(NOT_GRANTED, format!("a script of class `{}` draws nothing", author.name())));
    }
    if !alone {
        let detail = "a program that draws does nothing else: it returns nothing, proposes no word and changes nothing \
                      of the shell";
        return Err(LayerError::new(NOT_GRANTED, detail));
    }
    let easel = easel.ok_or_else(|| LayerError::new(NOT_GRANTED, "no display is there to draw on"))?;
    let sources = binding.sources();
    let source = sources.iter().find(|(module, ..)| *module == binding.module()).map_or(&[][..], |(.., text)| text);
    let others = sources.iter().filter(|(module, ..)| *module != binding.module());
    let maker = Maker {
        module: binding.module(),
        entry: binding.function(),
        author: author.name(),
        text: source,
        imports: others.map(|(.., text)| *text).collect(),
    };
    let jumbled_id = copied.jumbled.as_ref().map(|j| j.derived.identity());
    easel.draw(pad, &maker, (&copied.revision, &copied.state), jumbled_id, || stop.asked())
}

/// The literal digest by which the layer knows a word that was handed out.
fn literal(letters: &[i32]) -> String {
    let letters: Vec<i64> = letters.iter().map(|&letter| i64::from(letter)).collect();
    literal_digest(Alphabet::Full, &letters)
}

/// The words in `value`, however deep, in the order that it holds them, by their literal digests. Every kind of value
/// that prints a word is here; a text that only spells one is not a word.
fn words_in(value: &Value) -> Vec<String> {
    let (mut words, mut pending) = (Vec::new(), vec![value]);
    while let Some(value) = pending.pop() {
        match value {
            Value::Word(letters) => words.push(literal(letters)),
            Value::List(items) | Value::Set(items) | Value::Map(items) => pending.extend(items.items().iter().rev()),
            Value::Record(record) => pending.extend(record.fields().iter().rev().map(|(_, value)| value)),
            Value::Sum(sum) => pending.extend(sum.payload().iter().rev()),
            _ => {}
        }
    }
    words
}

/// The error of a run that left no interpreter run.
fn stopped(cause: Cause, stop: &Stop) -> LayerError {
    match cause {
        Cause::Refused(refused) => {
            let code = refused.codes.first().and_then(|code| intern(code).ok()).unwrap_or(RUNTIME_LOST);
            LayerError::new(code, format!("refused at the {} stage: {}", stage_name(refused.stage), refused.detail))
        }
        Cause::Lost(fault) => why::lost(fault, stop.shares()[1]),
        Cause::OtherSource => LayerError::new(RUNTIME_LOST, "the runtime was handed another source"),
    }
}

/// Installs a program that the editor's library activated: `program` (UTF-8 JSON, `program_len` bytes) is the `program`
/// of `m6e_activate`'s answer, `{"module", "entries", "author", "closure", "source", "file", "manifest", "lock",
/// "text"}`. The host checks the text again under policy table version 1, for the author class that it keeps for the
/// document ([`m6h_program_text`]) and for the module's exported commands (what it exports when it has none), and makes
/// it the module's active version. A text that is not the document's, another class, other entries, another closure
/// digest and a program that the policy refuses answer [`M6H_E_HOST`] with the host's code and reason and change nothing.
/// A document of the class `imported` or `unknown` answers the same with the code `LG3:capability.not_granted` until the
/// solver has agreed to its text (`script` and `agree` of [`crate::overlay::m6h_overlay_copies`]).
/// The imports of a script are resolved here again, with the copies that this host has in use, and the bundle's `manifest`
/// and `lock` count for nothing then. Once another text of an import by name is in use, no run of the module begins until it
/// is checked and activated again, and one in progress is void.
/// `runtime` (UTF-8, `runtime_len` bytes; the host's `c600-runtime` binary) is the program that later runs start; an
/// empty one leaves them without a runtime, and each then fails, since no run runs in this process. [`crate::m6h_answer`]
/// gives `{"version", "module", "rows", "closure", "previous"}`. The session holds its programs: a new session starts
/// with none.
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
            let program = utf8(program, program_len, "program")?;
            let runtime = if runtime_len == 0 { "" } else { utf8(runtime, runtime_len, "runtime program path")? };
            set(shell, program, runtime, None)
        })
    }
}

/// Makes `program` active in the open session, or with `kept` a version that was active when the solve was closed.
fn set(shell: &mut ShellHost, program: &str, runtime: &str, kept: Option<&KeptVersion>) -> Result<(), Failure> {
    let bundle = json::parse(program.as_bytes());
    let bundle = bundle.map_err(|_| (M6H_E_INVALID_ARGUMENT, "the program is not JSON".to_owned()))?;
    let named = |key: &str| bundle.get(key).and_then(Json::as_str).unwrap_or_default();
    let easel = (!shell.turns()?.programs.views.has_easel()).then(|| Easel::of(shell));
    let turns = shell.turns()?;
    if let Some(easel) = easel {
        turns.programs.views.set_easel(easel);
    }
    let bench = turns.programs.bench.clone();
    bench.see_files(turns.services());
    // Of several scripts with this text it is the one that the field shows. A kept version belongs to the script that it came from,
    // also where that has another text by now: a preview of it says so.
    let then = kept.and_then(|kept| kept.script.clone()).filter(|id| turns.services().script(id).is_some());
    let shown = turns.programs.bench.lock().document.script.clone();
    let digest = sha256_hex(named("text").as_bytes());
    let document = then.or_else(|| {
        let (_, documents) = turns.services().documents().ok()?;
        shown.and_then(|id| script_named(documents, &id, &digest)).or_else(|| script_with(documents, &digest))
    });
    let (session_identity, session_profile) =
        session_context(turns).map_err(|e| (M6H_E_HOST, format!("{}: {}", e.code, e.detail)))?;
    let (answer, reference) =
        turns.programs.install(&bundle, runtime, document, kept, &session_identity, session_profile)?;
    // The overlay takes a change of the shell only from a run of the version that is active here.
    overlay::activated(shell, named("module"), named("closure"), &reference);
    shell.turns()?.services().activated(named("module"), named("closure"));
    shell.answer = answer.canonical();
    Ok(())
}

/// Makes a version active again that was active when the open solve was closed. `program` and `runtime` are those of
/// [`m6h_set_program`], from a new check of its text, and `kept` (UTF-8 JSON, `kept_len` bytes) is what the window kept at the
/// activation: `{"text", "closure", "author", "script"}`, the digests of its text and its closure, its author class, and the id of
/// the open script that it came from or null. The text need not be the one in the editor, whose document stays as it is.
/// [`M6H_E_HOST`] with the reason, and nothing changes, when the text or the closure is another one; when the host's own record
/// of the solver's texts gives it another class than the kept one; when a version of the module is active already; and for all that
/// [`m6h_set_program`] refuses. Its rows are registered as after an activation. It runs nothing and writes nothing into the solve.
/// [`crate::m6h_answer`] is that of [`m6h_set_program`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `program` and `kept` point to their readable bytes; `runtime` is null
/// with length 0 or points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_restore_program(
    handle: *mut ShellHost,
    program: *const u8,
    program_len: usize,
    runtime: *const u8,
    runtime_len: usize,
    kept: *const u8,
    kept_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let program = utf8(program, program_len, "program")?;
            let runtime = if runtime_len == 0 { "" } else { utf8(runtime, runtime_len, "runtime program path")? };
            let malformed = || (M6H_E_INVALID_ARGUMENT, "the kept version is malformed".to_owned());
            let kept = json::parse(utf8(kept, kept_len, "kept version")?.as_bytes()).map_err(|_| malformed())?;
            let field = |key: &str| kept.get(key).and_then(Json::as_str).map(str::to_owned);
            let version = KeptVersion {
                text: field("text").ok_or_else(malformed)?,
                closure: field("closure").ok_or_else(malformed)?,
                author: field("author").ok_or_else(malformed)?,
                script: field("script"),
            };
            set(shell, program, runtime, Some(&version))
        })
    }
}

/// Whose the text with `digest` (UTF-8, `digest_len` bytes) is, as the host knows it, for the check of a text that no script of the
/// editor shows: [`crate::m6h_answer`] gives `{"version", "author", "lineage", "puzzle", "identity", "profile"}`, as
/// [`m6h_program_text`] does. The editor's document stays as it is.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `digest` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_known_text(handle: *mut ShellHost, digest: *const u8, digest_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let digest = utf8(digest, digest_len, "text digest")?;
            let context = shell.known().and_then(|known| known.context);
            let came = shell.bench.lock().texts().1.find(digest);
            shell.answer = whose(&came, context).canonical();
            Ok(())
        })
    }
}

/// How the host knows a text that came as `came`, and the puzzle and the profile that it is checked for.
fn whose(came: &Came, context: Option<(Identity, Profile)>) -> Json {
    let lineage = texts::lineage(came).iter().cloned().map(Json::String).collect();
    let (identity, profile) = context.unwrap_or((Identity::full(), Profile::Solving));
    json::object([
        ("version", Json::Int(PROGRAMS_VERSION)),
        ("author", text(texts::author(came).name())),
        ("lineage", Json::Array(lineage)),
        ("puzzle", text(puzzle_name(&identity))),
        ("identity", identity_json(&identity)),
        ("profile", text(profile.name())),
    ])
}

/// Tells the host that the editor's document changed, with or without a session: `digest` (UTF-8, `digest_len` bytes) is
/// the digest of its text (`digest` of `m6e_set_text`'s answer), or empty for a change whose digest follows. A run in
/// progress of the script that the editor shows is void from the first such call on, also when a later text is the old one
/// again, and so is a result that is no preview; those of another script stand. `route` (UTF-8, `route_len` bytes) says
/// how the text came: `typed`, `imported` or `forked`, the last with
/// `lineage` (UTF-8, `lineage_len` bytes; otherwise empty), a JSON array of module names, the parent first and the
/// shipped module it started from last. Another route counts as unknown. The document's author class only gets less
/// trusted by a call, until the digest is the empty text's. The route `opened` is a text that the session gave with one
/// of its scripts, and voids no run of an open script: its class starts anew, as the one that the host knows the text by,
/// also from an earlier run of the program, as `imported` where it knows none, and as `unknown` while its record of the texts does not read.
/// Its `lineage` is the id of that script alone in the array: two scripts can have one text. Empty, the host takes the open script
/// that has the text.
/// [`crate::m6h_answer`] gives `{"version", "author", "lineage", "notice"}`: the class that the document has then, which the
/// editor's library takes for its next check (`m6e_set_author`), and null or a line of that record that the solver must see,
/// which a call with a digest gives once.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `digest`, `route` and `lineage` are null with length 0 or
/// point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_program_text(
    handle: *mut ShellHost,
    digest: *const u8,
    digest_len: usize,
    route: *const u8,
    route_len: usize,
    lineage: *const u8,
    lineage_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let text = |text: *const u8, len: usize, what: &str| if len == 0 { Ok("") } else { utf8(text, len, what) };
            let digest = Some(text(digest, digest_len, "document digest")?).filter(|digest| !digest.is_empty());
            let route = text(route, route_len, "document route")?;
            let lineage = text(lineage, lineage_len, "document lineage")?;
            let names = |value: Json| -> Option<Vec<String>> {
                value.as_array()?.iter().map(|name| Some(name.as_str()?.to_owned())).collect()
            };
            let lineage = if lineage.is_empty() {
                Vec::new()
            } else {
                let malformed = || (M6H_E_INVALID_ARGUMENT, "the lineage is no JSON array of names".to_owned());
                json::parse(lineage.as_bytes()).ok().and_then(names).ok_or_else(malformed)?
            };
            let known = shell.known();
            let script = digest.filter(|_| route == "opened").and_then(|digest| {
                let documents = known.as_ref()?.documents.as_ref()?;
                match lineage.first() {
                    Some(id) => script_named(documents, id, digest),
                    None => script_with(documents, digest),
                }
            });
            let mut held = shell.bench.lock();
            held.tell(digest, route, lineage, script);
            let (document, texts) = held.texts();
            let notice = digest.and_then(|_| texts.take_line()).map_or(Json::Null, Json::String);
            let mut answer = whose(&document.came, known.and_then(|known| known.context));
            if let Json::Object(fields) = &mut answer {
                fields.insert("notice".to_owned(), notice);
            }
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// The newest run of a program and the last valid result, `{"version", "session", "run", "result", "others"}`; `session` is a
/// number that another session's answer never has, and `run` and `result` are null before the first.
///
/// - `others` says of which inputs the result is, as of a drawing ([`crate::own_views`]), when the controls of its script show
///   others now, or is null. It is beside `result`, which does not change by it.
/// - `run` is `{"job", "row", "status", "shares", "stands", "view", "given", "code", "detail", "stopped"}`. `shares` is
///   `{"steps", "time"}`, how many shares of its limits the solver gave the run; a repeat needs as many of steps. `stands`
///   is null, or `{"limit", "share", "detail"}` while the run stands at the limit `steps` or `time`: the number that
///   [`m6h_run_share`] takes for one more share, and what one run may take, in words. `status` is `running` (also while the
///   run stands, and while the preview of its word is computed), `completed`, `failed`, `cancelled`, `void` (the run's script, session, mode, state, protection or profile
///   changed while it ran) or `asks` (nothing ran, since the script
///   waits for its inputs first: [`inputs`]), with the code and reason of a failed or void one; `view` is `drawn` when the run drew the view that the panel shows, `none` when its program draws and there is
///   no drawing of this run, and null when the run is not the panel's ([`crate::own_views`]); `given` are its inputs, as
///   `[name, number]`.
/// - `result` is `{"job", "module", "entry", "author", "profile", "closure", "source", "document", "word", "block",
///   "parts", "output", "type", "state", "preview", "label", "commit", "customisation", "filter", "code", "detail"}`: the program and the
///   digests of the version that ran, the word's provenance block and its parts' digests, and how far the word came.
///   `document` is the digest of the text that ran, and `"older": true` stands beside it while that script has another text
///   now; a preview stays all the same.
///   `type` is the type of `output` as a script writes it, or null where the language has no literal for its values.
///   `state` is `value` (no preview), `preview` (with the preview's ID and its label, `source` of the preview's summary),
///   `committed` (with the commit's event), `staged` or `void`; `code` and `detail` say why a word is no preview or why
///   the result is void. A `staged` result is a program's changes of the shell: `customisation` is
///   `{"operations", "run", "module", "entry"}`, what it asks for, the number by which
///   [`overlay::m6h_overlay_preview`] is asked for it and the script that asks; it is null for every other result. A
///   `staged` result whose `customisation` is null asks for a filter: `filter` is `{"argument", "command", "press"}`, the
///   press on a preset's or a saved filter's button that the window makes; it is null for every other result. `press` is
///   the solver's input that ran the script, for the record of a unit, and 0 without one ([`evidence::behind`]).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_program_result(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            track(shell.turns()?).map_err(|e| (M6H_E_HOST, e))?;
            deliver(shell)?;
            shell.answer = shell.turns()?.programs.answer().canonical();
            Ok(())
        })
    }
}

/// The ends of the open session's last runs after the one with the number `after`, `{"version", "session", "ends"}`, the
/// oldest first. `after` is a number of the session `session` (as [`m6h_program_result`] names it); of another open session
/// the answer has all. Each is `{"number", "job", "module", "entry", "document", "script", "inputs", "control", "shares",
/// "status", "output", "type", "cut", "code", "detail"}`: `number` rises by one, so a missing one is an end that is not
/// kept any more; `document` is the open script of the program and `script` its file's name at the run's start, or null;
/// `inputs` are those that the solver gave the run, as `[name, number]`, `control` says whether the turning of a control
/// started it, and `shares` are as in a run; `output` is what a completed run left, without the `cut` bytes that are gone,
/// and `type` is as in a result; `code` and `detail` say why it failed or is void, or why what it left is no preview.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_program_ends(handle: *mut ShellHost, session: u64, after: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            // Whether the overlay takes what the last run asked of the shell belongs to its end.
            deliver(shell)?;
            let programs = &shell.turns()?.programs;
            let ends = programs.ends.after(if session == programs.session { after } else { 0 });
            let (version, session) = (Json::Int(PROGRAMS_VERSION), Json::Int(programs.session as i64));
            shell.answer = json::object([("version", version), ("session", session), ("ends", ends)]).canonical();
            Ok(())
        })
    }
}

/// Gives the run `job` that stands at a limit one more share of it, for one press of the solver (OV-11). `share` is the number
/// that [`m6h_program_result`] names in the run's `stands`, so a press that was meant for an earlier question gives nothing.
/// Any other number, another run and a run that does not stand answer [`M6H_E_HOST`] with the reason. Nothing else gives a
/// share. `job.stop` ends a run that stands, with the end of its limit.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_run_share(handle: *mut ShellHost, job: u64, share: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let given = give_share(shell.turns()?, job, share);
            given.map_err(|error| (M6H_E_HOST, format!("{}: {}", error.code, error.detail)))
        })
    }
}

#[cfg(test)]
mod tests;
