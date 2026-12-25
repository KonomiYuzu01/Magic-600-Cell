//! The customisation overlay (K2's package C1) and the check of the kernel zone's files, over [`c600_overlay`].
//!
//! The host calls [`start`] once, at the end of [`crate::m6h_create`]: it starts the check of the kernel's files on a
//! thread of its own. It calls [`gate`] (and [`specs`]) for every session it opens and runtime it starts: a session
//! opens only once that check has passed and produced a [`Gate`] proof, and only on a verified twist menu (and runtime)
//! from the checked list. A damaged overlay never fails either.
//!
//! The window then drives the overlay, in this order:
//!
//! 1. [`m6h_overlay_open`] reads the overlay file, or in safe mode leaves it alone; [`m6h_overlay_state`] says what was
//!    found. The startup damage notice is delivered at most once.
//! 2. [`m6h_overlay_lay`] lays it over the product that the window describes, and answers the layouts, the keys and the
//!    theme values in force. An open session gets its keys at once, keeping its live grip arguments and registered tool
//!    bindings.
//! 3. [`m6h_overlay_preview`] or [`m6h_overlay_undo`] answers what a write would change; [`m6h_overlay_commit`] writes it
//!    once the solver has confirmed it, and answers what [`m6h_overlay_lay`] does, or in fields what became of the change
//!    when it does not simply succeed.
//!
//! A script's changes (K2's package C2; draft) take the same way. [`m6h_overlay_preview`] plans what a completed run
//! staged as one change of the open session, and [`m6h_overlay_commit`] is the solver's Apply:
//!
//! - The run is the host's own: [`completed`] keeps what a job of the open session answered, with the check that its
//!   module passed ([`activated`]), and the window names it by its number. No caller says what a run asked for.
//! - The session's journal comes first ([`c600_command::customisation`]). Only once the change is durable there is the
//!   overlay file replaced, if it is still the one that the change was made over, and the keys and the look put in force
//!   with it. A journal write that failed publishes nothing.
//! - While the fate of a journal write is not known, [`m6h_overlay_state`] says `unknown`, and nothing is previewed or
//!   written, not even an earlier change or an overlay file, until the session is opened again.
//! - A layout undo or redo that steps such a change is published by the next call of this module; until then the session
//!   refuses the next one. The window calls [`m6h_overlay_state`] after one and takes over what is in force; that answer
//!   waits for it when another call published the step.
//! - An undo, a redo and a change that is applied again pass the check that a new change passes, over the program and the
//!   tools as they are then. When the file cannot be replaced, when not all of the change fits any more, or when the
//!   program stopped before the file was there, nothing of it is in force and the change waits: [`m6h_overlay_state`]
//!   says `pending` with the reason and what the change is, no other overlay is previewed, and the solver either applies
//!   it again (a preview of `{"retry": true}`, which writes no second journal entry) or undoes it in the layout history.
//!   Opening a session publishes nothing.
//! - A preview, a retry's included, belongs to the session that was open when it was made, and ends with it.
//! - A file that is neither the change's start nor its end belongs to a later change. It is never written over.
//! - A change is `published` only while the file has it and every entry of it is in force. When a part of it is not,
//!   because a tool or a layout is not there any more, the state says `incomplete`, which entries have no effect, and
//!   why; that holds nothing else up.
//! - What decides this outlasts the program. A file that takes a change's place is written with a note of it
//!   ([`c600_overlay::Noted`]); a file that came to be as it is without one leaves the change `unknown`, which holds
//!   nothing else up. The layout in use is in no file: after a restart the change that shows one is `unconfirmed`, and the
//!   answers show its layout again, until the window says with [`m6h_overlay_shown`] that it does.
//! - A key has one entry in one context. Of two in a file by hand one counts; the other one is among the dropped entries
//!   with the code `duplicate`, and the next write leaves it out.
//!
//! The answers are JSON ([`crate::m6h_answer`]) with `version` [`OVERLAY_VERSION`]. A fault of the overlay's own is in an
//! answer or in a refusal's message, which name files and never a folder. The exports' C# declarations belong in
//! `HostLibrary.Overlay.cs`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_command::customisation::{Operation, OverlayStep, Run, Staged, BEHIND};
use c600_command::keys::keymap::bindable;
use c600_command::{code, CommandLayer, Status, Table};
use c600_input::BindingSpec;
use c600_kernel::json::{self, Value};
use c600_kernel::parallel::Background;
use c600_kernel::Kernel;
use c600_overlay::kernel::{check, Changed, Verified};
use c600_overlay::{
    changes, content, lay, one_each, plan, step, stored_changes, with_parts, without_effect, Binding, CommitError,
    Dropped, Found, Laid, Layout, Noted, Overlay as File, Prepared, Product, Store, WriteStep, LAYOUT_IN_USE,
};
use c600_session::JournalStore;

use crate::results::{refused, Refusal};
use crate::turns::{self, Puzzle};
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

/// The version field of every JSON object this module answers.
pub const OVERLAY_VERSION: i64 = 1;

/// Whether this host binary was compiled as a product build (`M600_PRODUCT_BUILD=1` set by `build_product.py`).
/// A product build requires both `kernel.json` and `product.json` and never falls back to development-checkout mode.
pub const PRODUCT_BUILD: bool = match option_env!("M600_PRODUCT_BUILD") {
    Some(value) => matches!(value.as_bytes(), b"1"),
    None => false,
};

/// The code of a session that does not open because a kernel file is not the one that was built.
pub const KERNEL_CHANGED: &str = "m6h:kernel.changed";
/// The code of an overlay call that is refused.
pub const REFUSED: &str = "m6h:overlay.refused";
/// Why nothing of the overlay is prepared or published while the journal cannot say which change is the last.
const UNKNOWN: &str = "it is not known whether the last change in this session was recorded; your customisations stay \
                       as they are until the session is opened again";
/// Why no change is applied again in a session whose journal is not read to its end.
const UNREAD: &str = "this session's history cannot be read to its end, so it is not known which change is its last";

/// Why the last change is not said to be in use as a whole after a restart, although everything else of it is.
const UNCONFIRMED: &str = "this change is recorded, but it is not confirmed that its layout is shown";
/// Why no one but the host says what a run asked for.
const NO_RUN: &str =
    "a change of your customisations comes from a run that this program made itself, and this version does not run \
     your programs yet";
/// How many completed runs of a session wait for their preview.
const RUNS: usize = 16;

/// The code of a commit whose change the session's journal did not take. It alone keeps the preview.
const NOT_RECORDED: &str = "not-recorded";

/// What the open session's language modules add to the product.
#[derive(Clone, Debug, Default, PartialEq)]
struct LiveTools {
    puzzle: Option<Puzzle>,
    /// The registered tool bindings, identified by origin.
    keys: Vec<BindingSpec>,
    /// The registered rows that only show something and take no argument, with their kinds: a key may go to one.
    rows: BTreeMap<String, String>,
    /// The language modules that the session uses, each with its checked version, once the host was told of it
    /// ([`activated`]).
    modules: BTreeMap<String, Option<Active>>,
}

/// The version of a module that the session uses: the digest of its closure, and the reference of the check that it
/// passed, which covers its entries, its grants and the policy. One closure may be approved again with others.
#[derive(Clone, Debug, PartialEq)]
struct Active {
    closure: String,
    reference: String,
}

/// What a completed run of the solver's own program staged, as the host's record of the job has it.
struct Completed {
    operations: Vec<Operation>,
    run: Run,
    /// The version of the module that ran.
    version: Active,
}

/// The session that something belongs to: this one opening of it, and its epoch. The session's name does not tell two
/// openings apart.
#[derive(Clone)]
struct Place {
    instance: Arc<()>,
    epoch: u64,
}

impl PartialEq for Place {
    fn eq(&self, other: &Place) -> bool {
        Arc::ptr_eq(&self.instance, &other.instance) && self.epoch == other.epoch
    }
}

/// The one preview that waits for the solver.
struct Shown {
    id: u64,
    prepared: Prepared,
    /// What the session's modules had registered when the preview was made.
    tools: LiveTools,
    /// The session that was open then, if any.
    place: Option<Place>,
    way: Way,
}

/// How a confirmed preview is carried out.
enum Way {
    /// The overlay file is written, with no entry in a session.
    File,
    /// A script's change goes through the session's journal first.
    Script(Box<Staged>),
    /// The journal holds this step already; only the settings in force are behind.
    Retry(Box<OverlayStep>),
}

/// Where the session's last change of the customisations stands against the settings in force.
enum Recorded {
    /// The settings have it, and all of it is in force.
    Published,
    /// The settings have it, but these entries of it have no effect, each with the reason.
    Incomplete(Box<OverlayStep>, Vec<(String, String)>),
    /// The settings have it, and it shows a layout that the window has not said to show, in this run or an earlier one.
    Unconfirmed(Box<OverlayStep>),
    /// The settings are still the ones before it. With the reason, once this run failed to put it in force.
    Pending(Box<OverlayStep>, Option<String>),
    /// A later change took its place.
    Other,
    /// The settings are the ones before it, and nothing says how that came to be, for this reason.
    Unclear(Box<OverlayStep>, String),
    /// The journal cannot say which change is the last one. With `fate`, the fate of a write of this run is not known,
    /// and nothing of the overlay is prepared or published until it is.
    Unknown { fate: bool },
}

impl Recorded {
    /// The word of [`m6h_overlay_state`], and its reason.
    fn told(&self) -> (&'static str, Option<String>) {
        match self {
            Recorded::Published => ("published", None),
            Recorded::Incomplete(_, left) => {
                let reasons: Vec<&str> = left.iter().map(|(_, reason)| reason.as_str()).collect();
                ("incomplete", Some(reasons.join("; ")))
            }
            Recorded::Unconfirmed(_) => ("unconfirmed", Some(UNCONFIRMED.to_owned())),
            Recorded::Pending(_, reason) => ("pending", reason.clone()),
            Recorded::Other => ("other", None),
            Recorded::Unclear(_, reason) => ("unknown", Some(reason.clone())),
            Recorded::Unknown { fate } => ("unknown", Some(if *fate { UNKNOWN } else { UNREAD }.to_owned())),
        }
    }

    /// The change, when it may be put in force again.
    fn again(self) -> Option<Box<OverlayStep>> {
        match self {
            Recorded::Pending(step, _) | Recorded::Incomplete(step, _) | Recorded::Unclear(step, _) => Some(step),
            _ => None,
        }
    }

    /// The entries that have no effect, as [`m6h_overlay_state`] lists them.
    fn no_effect(&self) -> Value {
        let Recorded::Incomplete(_, left) = self else { return Value::Array(Vec::new()) };
        let one = |(place, reason): &(String, String)| json::object([("place", text(place)), ("reason", text(reason))]);
        Value::Array(left.iter().map(one).collect())
    }
}

/// Why a commit does not simply succeed, in the words that [`m6h_overlay_commit`] explains.
struct CommitFault {
    code: &'static str,
    /// Whether the settings are in force all the same.
    published: bool,
    /// Where the change stands that was to be put in force.
    recorded: &'static str,
    failure: Failure,
}

impl CommitFault {
    fn new(code: &'static str, recorded: &'static str, failure: Failure) -> CommitFault {
        CommitFault { code, published: false, recorded, failure }
    }

    /// The commit's answer, over what the window takes over when the settings are in force.
    fn told(&self, in_force: Option<Value>) -> Value {
        let mut answer = in_force.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
        let fields = [
            ("version", Value::Int(OVERLAY_VERSION)),
            ("code", text(self.code)),
            ("published", Value::Bool(self.published)),
            ("recorded", text(self.recorded)),
            ("message", text(reason(&self.failure))),
        ];
        answer.extend(fields.map(|(name, value)| (name.to_owned(), value)));
        Value::Object(answer)
    }
}

/// A call that is refused before it did anything.
impl From<Failure> for CommitFault {
    fn from(failure: Failure) -> CommitFault {
        CommitFault::new("refused", "no", failure)
    }
}

/// The overlay file's own refusal of a write.
impl From<CommitError> for CommitFault {
    fn from(CommitError { published, changed, message }: CommitError) -> CommitFault {
        let code = match (published, changed) {
            (true, _) => "not-synced",
            (false, true) => "stale",
            (false, false) => "not-written",
        };
        CommitFault { code, published, recorded: "no", failure: refuse(message) }
    }
}

impl From<CommitFault> for Failure {
    fn from(fault: CommitFault) -> Failure {
        fault.failure
    }
}

/// Proof that the startup kernel check passed for one [`Overlay`] handle. Only [`gate`] and, outside a product build,
/// [`checkout_gate`] construct a value of this type.
#[derive(Clone, Debug)]
pub struct Gate {
    verified: Option<Verified>,
    owner: Arc<OnceLock<Result<Option<Verified>, Changed>>>,
}

impl Gate {
    /// Whether this proof was produced by `overlay`'s kernel check.
    pub fn belongs_to(&self, overlay: &Overlay) -> bool {
        Arc::ptr_eq(&self.owner, &overlay.checked)
    }

    /// Verifies that `path` is a checked `"twist menu"` file and re-hashes the bytes read from it. Returns `Ok(None)`
    /// only in development-checkout mode when no kernel list was present.
    pub fn verify_menu(&self, path: &Path) -> Result<Option<Vec<u8>>, Refusal> {
        let Some(verified) = self.verified.as_ref() else {
            return Ok(None);
        };
        verified
            .read_verified("twist menu", path)
            .map(Some)
            .map_err(|Changed { part, message }| {
                Refusal::new(
                    KERNEL_CHANGED,
                    format!("no session opens, because a file of the program changed ({part}): {message}"),
                )
            })
    }

    /// Verifies that `path` is a checked `"language runtime"` file and re-hashes its bytes on disk.
    pub fn verify_runtime(&self, path: &Path) -> Result<(), Refusal> {
        let Some(verified) = self.verified.as_ref() else {
            return Ok(());
        };
        verified.verify_file("language runtime", path).map_err(|Changed { part, message }| {
            Refusal::new(
                KERNEL_CHANGED,
                format!("the runtime does not start, because a file of the program changed ({part}): {message}"),
            )
        })
    }
}

/// The overlay a handle holds.
#[derive(Default)]
pub struct Overlay {
    checked: Arc<OnceLock<Result<Option<Verified>, Changed>>>,
    checking: Mutex<Option<Background<()>>>,
    store: Option<Store>,
    product: Option<Product>,
    laid: Option<Laid>,
    prepared: Option<Shown>,
    previews: u64,
    /// The session and its last change that this run put in force, so that the window gets its layout from this run.
    delivered: Option<(Arc<()>, OverlayStep)>,
    /// The session, its last change that this run could not put in force, and the reason.
    behind: Option<(Arc<()>, OverlayStep, String)>,
    /// The session, and the checked version of each module that it uses ([`activated`]).
    modules: Option<(Arc<()>, BTreeMap<String, Active>)>,
    /// The session, and what its completed runs staged, by their numbers ([`completed`]).
    runs: Option<(Place, BTreeMap<u64, Completed>)>,
    /// The number of the last completed run. No number is used twice, whatever the session.
    last_run: u64,
    /// What was put in force since the window was last told ([`Overlay::keep`]).
    unseen: Option<Value>,
}

/// Starts the check of the program's files beside `assets`, the folder that the kernel was loaded from, using the
/// compile-time [`PRODUCT_BUILD`] mode.
pub fn start(assets: &Path, kernel: &Kernel) -> Result<Overlay, Refusal> {
    start_with_mode(assets, kernel, PRODUCT_BUILD)
}

/// Starts the check of the program's files beside `assets` with an explicit `product` mode flag. In a product build
/// ([`PRODUCT_BUILD`]), product mode cannot be turned off (`product || PRODUCT_BUILD`).
pub fn start_with_mode(assets: &Path, _kernel: &Kernel, product: bool) -> Result<Overlay, Refusal> {
    let product = product || PRODUCT_BUILD;
    let overlay = Overlay::default();
    let resolved = std::fs::canonicalize(assets).ok();
    let build = resolved
        .as_deref()
        .and_then(Path::parent)
        .or_else(|| assets.parent())
        .map(PathBuf::from)
        .unwrap_or_default();
    let checked = Arc::clone(&overlay.checked);
    let job = Background::start("m6h-kernel-check", move || {
        let _ = checked.set(check(&build, product));
    });
    *overlay.checking.lock().unwrap_or_else(PoisonError::into_inner) = Some(job);
    Ok(overlay)
}

/// Waits for the check of the kernel's files, and returns a [`Gate`] proof on success or refuses when a file changed
/// or when the check did not finish.
pub fn gate(overlay: &Overlay) -> Result<Gate, Refusal> {
    if let Some(job) = overlay.checking.lock().unwrap_or_else(PoisonError::into_inner).take() {
        job.join();
    }
    match overlay.checked.get() {
        Some(Ok(verified)) => Ok(Gate { verified: verified.clone(), owner: Arc::clone(&overlay.checked) }),
        Some(Err(Changed { part, message })) => Err(Refusal::new(
            KERNEL_CHANGED,
            format!("no session opens, because a file of the program changed ({part}): {message}"),
        )),
        None => Err(Refusal::new(
            KERNEL_CHANGED,
            "no session opens, because the check of the program's files did not finish",
        )),
    }
}

/// The proof for the entry points that open a session without a host handle, which tests and fixtures use. A product
/// build has no such way in and refuses.
pub fn checkout_gate() -> Result<Gate, Refusal> {
    if PRODUCT_BUILD {
        return Err(Refusal::new(KERNEL_CHANGED, "no session opens without the check of the program's files"));
    }
    Ok(Gate { verified: None, owner: Arc::default() })
}

fn puzzle_index(puzzle: Puzzle) -> usize {
    match puzzle {
        Puzzle::JumbleOff => 0,
        Puzzle::JumbleOn => 1,
    }
}

/// Whether `spec` originated from a session-registered user tool (`Turns::register_row`, `tool.<module>.<entry>`).
fn is_tool_binding(spec: &BindingSpec) -> bool {
    spec.command.starts_with("tool.")
}

/// The open session's layer.
fn layer(shell: &mut ShellHost) -> Option<&mut CommandLayer<JournalStore>> {
    shell.turns.as_mut()?.layer().ok()
}

fn place(shell: &mut ShellHost) -> Option<Place> {
    let layer = layer(shell)?;
    Some(Place { instance: Arc::clone(layer.instance()), epoch: layer.revision().epoch })
}

/// Tells the overlay which checked version of the language module `module` the open session uses from now on: the digest
/// of its closure and the reference of its check (`c600_module`'s `Binding::digest` and `Binding::reference`, in
/// lower-case hexadecimal). A preview that was made with another version of any module is refused at its commit, and so
/// is the run of another version of `module` at its preview. The same closure with another approval is another version.
///
/// Nothing in the host activates a module yet, so no export reaches this: the runs' package (K2's P6) calls it where it
/// activates one, and again wherever that approval is replaced. Until then a registered module has no version here. It
/// cannot fail, since the module is active by then; without an open session there is nothing to tell.
pub fn activated(shell: &mut ShellHost, module: &str, closure: &str, reference: &str) {
    // A session that is lost on the way has no module either.
    let _ = shell.drain_keys();
    let Some(Place { instance, .. }) = place(shell) else { return };
    let Some(overlay) = shell.overlay.as_mut() else { return };
    let mut modules = overlay.modules.take().filter(|(at, _)| Arc::ptr_eq(at, &instance)).unwrap_or_default().1;
    modules.insert(module.to_owned(), Active { closure: closure.to_owned(), reference: reference.to_owned() });
    overlay.modules = Some((instance, modules));
}

/// Keeps what a run of the solver's own program staged, once its job has completed in the open session, and answers the
/// number by which [`m6h_overlay_preview`] is asked for it. This is the one way in for a script's change.
///
/// `answer` is what the job answered, whole: `{"operations", "module", "entry", "author", "closure", "source",
/// "policy"}`, with the solver as its author. `reference` is the reference of the check of the version that ran, from
/// the host's own record of the job. The run is refused when that is not the version of the module that the session uses
/// ([`activated`]). It belongs to this opening of the session and its epoch, and ends with them.
///
/// Nothing in the host runs a program yet, so no export reaches this, and until the runs' package (K2's P6) calls it
/// where such a job ends, only the tests do. P6 puts the number in what it tells the window of the job.
pub fn completed(shell: &mut ShellHost, answer: &Value, reference: &str) -> Result<u64, Failure> {
    shell.drain_keys()?;
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let mut run = answer.as_object().ok_or_else(|| malformed("not what a run answers"))?.clone();
    let operations = run.remove("operations").ok_or_else(|| malformed("not what a run answers"))?;
    let operations = Operation::list(&operations).map_err(|message| malformed(&message))?;
    let run = Run::from_json(&Value::Object(run));
    let run = run.ok_or_else(|| malformed("the run of your own program that asks for them is not named whole"))?;
    let at = place(shell).ok_or_else(|| refuse("no session is open"))?;
    let done = Completed {
        version: Active { closure: run.closure.clone(), reference: reference.to_owned() },
        operations,
        run,
    };
    in_use(&live_tools(shell), &done)?;
    let overlay = held(shell)?;
    overlay.last_run += 1;
    let mut runs = overlay.runs.take().filter(|(of, _)| *of == at).map(|(_, runs)| runs).unwrap_or_default();
    runs.insert(overlay.last_run, done);
    while runs.len() > RUNS {
        runs.pop_first();
    }
    overlay.runs = Some((at, runs));
    Ok(overlay.last_run)
}

/// Refuses the run `done` when the session uses another version of its module, or none that the host knows.
fn in_use(tools: &LiveTools, done: &Completed) -> Result<(), Failure> {
    match tools.modules.get(&done.run.module).is_some_and(|now| now.as_ref() == Some(&done.version)) {
        true => Ok(()),
        false => {
            let module = &done.run.module;
            Err(refuse(format!("another version of {module} is in use since this run; run it again")))
        }
    }
}

/// What the open session's language modules have registered.
fn live_tools(shell: &mut ShellHost) -> LiveTools {
    let told = shell.overlay.as_ref().and_then(|overlay| overlay.modules.clone());
    let instance = place(shell).map(|place| place.instance);
    let versions = told.filter(|(at, _)| instance.is_some_and(|instance| Arc::ptr_eq(at, &instance)));
    let mut modules: BTreeMap<String, Option<Active>> =
        versions.into_iter().flat_map(|(_, versions)| versions).map(|(module, now)| (module, Some(now))).collect();
    let Some(turns) = shell.turns.as_mut() else { return LiveTools::default() };
    if let Ok(layer) = turns.layer() {
        let table = layer.table();
        let defined = table.rows().filter(|row| table.language_defined(&row.id));
        for overlay in defined.filter_map(|row| row.overlay.as_ref()) {
            modules.entry(overlay.module.clone()).or_default();
        }
    }
    let shows = |table: &Table| {
        let bare = table.rows().filter(|row| table.metadata(&row.id).is_some_and(|held| held.requires.is_empty()));
        bare.filter(|row| bindable(table, &row.id))
            .map(|row| (row.id.clone(), format!("{:?}", row.kind).to_lowercase()))
            .collect()
    };
    LiveTools {
        puzzle: Some(turns.puzzle()),
        keys: turns.bindings().iter().filter(|spec| is_tool_binding(spec)).cloned().collect(),
        rows: turns.layer().map(|layer| shows(layer.table())).unwrap_or_default(),
        modules,
    }
}

/// `product` with `tools`: their rows beside its own, and their keys attached to the open session's puzzle so `lay()`
/// checks each overlay binding against them.
fn with_tools(product: &Product, tools: &LiveTools) -> Product {
    let mut next = product.clone();
    next.commands.extend(tools.rows.clone());
    next.tool_bindings = vec![Vec::new(); next.router.len()];
    if let Some(puzzle) = tools.puzzle {
        let idx = puzzle_index(puzzle);
        if idx < next.tool_bindings.len() {
            next.tool_bindings[idx] = tools.keys.clone();
        }
    }
    next
}

/// `specs`, the built-in key bindings of `puzzle`, with the overlay's changes.
pub fn specs(overlay: &Overlay, puzzle: Puzzle, specs: &[BindingSpec]) -> Result<Vec<BindingSpec>, Refusal> {
    let _gate = gate(overlay)?;
    Ok(overlay.laid.as_ref().map_or_else(|| specs.to_vec(), |laid| laid.router[puzzle_index(puzzle)].clone()))
}

impl Overlay {
    fn store(&self) -> Result<&Store, Failure> {
        self.store.as_ref().ok_or_else(|| refuse("the overlay is not open"))
    }

    /// `file` over the product with `tools` taking part in per-binding checks, or a refusal when not laid yet.
    fn over(&self, file: &File, tools: &LiveTools) -> Result<Laid, Failure> {
        self.product
            .as_ref()
            .map(|product| lay(&with_tools(product, tools), file))
            .ok_or_else(|| refuse("the overlay is not laid yet"))
    }

    /// The settings in force, with one entry for each place over the program with `tools`, or none while they are not in
    /// use: before they are opened and laid, and in safe mode.
    fn settings(&self, tools: impl FnOnce() -> LiveTools) -> Option<File> {
        let file = self.store.as_ref().filter(|store| *store.found() != Found::SafeMode)?.overlay();
        let one = one_each(file, self.laid.as_ref()?);
        match one == *file {
            true => Some(one),
            false => Some(one_each(file, &self.over(file, &tools()).ok()?)),
        }
    }

    /// Keeps `prepared` as the one preview (pinned to `tools` and `place`) and answers what it changes against the state
    /// that was really applied (`self.laid`), never recomputing the baseline from today's tools. `left` is what is left
    /// out of the file that was asked for, when `prepared` has not all of its entries.
    fn preview(
        &mut self,
        prepared: Prepared,
        tools: LiveTools,
        place: Option<Place>,
        way: Way,
        left: Option<Vec<Dropped>>,
    ) -> Result<(u64, Value), Failure> {
        let then = self.over(prepared.overlay(), &tools)?;
        let [changes, stored] = self.lists(prepared.overlay(), &then)?;
        self.previews += 1;
        self.prepared = Some(Shown { id: self.previews, prepared, tools, place, way });
        let answer = json::object([
            ("version", Value::Int(OVERLAY_VERSION)),
            ("id", Value::Int(self.previews as i64)),
            ("digest", text(&then.digest)),
            changes,
            stored,
            ("look", look(&then)),
            ("dropped", dropped(left.as_ref().unwrap_or(&then.dropped))),
        ]);
        Ok((self.previews, answer))
    }

    /// The lists `changes` and `stored` of [`m6h_overlay_preview`] for the file `next`, laid as `then`.
    fn lists(&self, next: &File, then: &Laid) -> Result<[(&'static str, Value); 2], Failure> {
        let now = self.laid.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
        let changes = changes(now, then).into_iter().map(|change| {
            json::object([("place", text(&change.place)), ("before", change.before), ("after", change.after)])
        });
        let stored = stored_changes((self.store()?.overlay(), now), (next, then)).into_iter().map(|change| {
            json::object([
                ("place", text(&change.place)),
                ("before", change.before),
                ("after", change.after),
                ("reason", change.reason.as_deref().map_or(Value::Null, text)),
            ])
        });
        Ok([("changes", Value::Array(changes.collect())), ("stored", Value::Array(stored.collect()))])
    }

    /// Keeps `answer`, which tells what was just put in force, until the window takes it over. An earlier one that the
    /// window has not taken is out of date but for the layout that it shows, which stays unless `answer` shows one.
    fn keep(&mut self, mut answer: Value) {
        let layout = self.unseen.take().and_then(|earlier| earlier.get(LAYOUT_IN_USE).cloned());
        if let (Value::Object(fields), Some(layout)) = (&mut answer, layout) {
            fields.entry(LAYOUT_IN_USE.to_owned()).or_insert(layout);
        }
        self.unseen = Some(answer);
    }

    /// What the window takes over now, as it leaves: a layout that it shows is one of its own layouts. When a later write
    /// took that layout away, none is shown, and `dropped` says so.
    fn take(&mut self) -> Option<Value> {
        let mut answer = self.unseen.take()?;
        let Some(id) = answer.get(LAYOUT_IN_USE).and_then(Value::as_str).map(str::to_owned) else {
            return Some(answer);
        };
        let layouts = answer.get("layouts").and_then(|layouts| layouts.get("workspaces")).and_then(Value::as_array);
        let is = |one: &Value| one.get("id").and_then(Value::as_str) == Some(id.as_str());
        if !layouts.is_some_and(|layouts| layouts.iter().any(is)) {
            if let Value::Object(fields) = &mut answer {
                fields.remove(LAYOUT_IN_USE);
                let (place, message) = (LAYOUT_IN_USE.to_owned(), format!("there is no layout {id}"));
                let gone = dropped(&[Dropped { place, code: "unknown-layout", message }]);
                if let (Some(Value::Array(all)), Value::Array(gone)) = (fields.get_mut("dropped"), gone) {
                    all.extend(gone);
                }
            }
        }
        Some(answer)
    }

    /// `recorded` is [`recorded`]'s, `pending` what [`waiting`] tells of it, and `fault` why [`settle`] could not publish
    /// a step just now. The window takes over what it was not told of yet.
    fn state(&mut self, recorded: Option<&Recorded>, pending: Value, fault: Option<&Failure>) -> Value {
        let no_effect = recorded.map_or(Value::Array(Vec::new()), Recorded::no_effect);
        let (recorded, waits) = recorded.map(Recorded::told).map_or((None, None), |(word, why)| (Some(word), why));
        let line = self.store.as_mut().and_then(Store::take_notice);
        let found = self.store.as_ref().map(Store::found);
        let file = match found {
            None => "not-open",
            Some(Found::SafeMode) => "safe-mode",
            Some(Found::None) => "none",
            Some(Found::Used) => "used",
            Some(Found::SetAside { .. }) => "set-aside",
        };
        let (kernel, part) = match self.checked.get() {
            None => ("checking", None),
            Some(Ok(None)) => ("unlisted", None),
            Some(Ok(Some(_))) => ("checked", None),
            Some(Err(changed)) => ("changed", Some(changed.part.as_str())),
        };
        let or_null = |value: Option<&str>| value.map_or(Value::Null, text);
        json::object([
            ("version", Value::Int(OVERLAY_VERSION)),
            ("safe_mode", Value::Bool(found == Some(&Found::SafeMode))),
            ("file", text(file)),
            ("line", or_null(line.as_deref())),
            ("overlay", self.store.as_ref().map_or(Value::Null, |store| store.overlay().json())),
            ("digest", or_null(self.laid.as_ref().map(|laid| laid.digest.as_str()))),
            ("kernel", json::object([("state", text(kernel)), ("part", or_null(part))])),
            ("recorded", or_null(recorded)),
            ("reason", or_null(waits.as_deref())),
            ("no_effect", no_effect),
            ("pending", pending),
            ("fault", or_null(fault.map(reason))),
            ("applied", self.take().unwrap_or(Value::Null)),
        ])
    }
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn refuse(message: impl Into<String>) -> Failure {
    refused(Refusal::new(REFUSED, message))
}

/// The sentence of a refusal, without its code.
fn reason(failure: &Failure) -> &str {
    let (_, message) = failure;
    message.strip_prefix(REFUSED).and_then(|rest| rest.strip_prefix(": ")).unwrap_or(message)
}

fn dropped(dropped: &[Dropped]) -> Value {
    let one = |one: &Dropped| {
        json::object([("place", text(&one.place)), ("code", text(one.code)), ("message", text(&one.message))])
    };
    Value::Array(dropped.iter().map(one).collect())
}

/// What the window takes over: the layouts and the keys as the design files that its own readers read (the keys as an
/// override of the shipped ones), and the theme values by the stored appearance's names.
fn answer(laid: &Laid) -> Value {
    json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("digest", text(&laid.digest)),
        (
            "layouts",
            json::object([
                ("format", text("magic600-design-workspaces")),
                ("version", Value::Int(1)),
                ("workspaces", Value::Array(laid.layouts.iter().map(Layout::json).collect())),
            ]),
        ),
        (
            "keymap",
            json::object([
                ("format", text("magic600-design-keymap")),
                ("version", Value::Int(1)),
                ("radials", json::object([])),
                ("bindings", Value::Array(laid.keymap.iter().map(Binding::json).collect())),
            ]),
        ),
        ("look", look(laid)),
        ("dropped", dropped(&laid.dropped)),
    ])
}

/// The theme values of `laid`, by the stored appearance's names.
fn look(laid: &Laid) -> Value {
    Value::Object(laid.look.iter().map(|(name, value)| (name.clone(), text(value))).collect())
}

/// `answer` with the layout to show, if there is one.
fn showing(mut answer: Value, layout: Option<&Value>) -> Value {
    if let (Value::Object(fields), Some(layout)) = (&mut answer, layout) {
        fields.insert(LAYOUT_IN_USE.to_owned(), layout.clone());
    }
    answer
}

fn held(shell: &mut ShellHost) -> Result<&mut Overlay, Failure> {
    shell.overlay.as_mut().ok_or_else(|| refused(Refusal::not_installed("the customisation overlay")))
}

/// Gives an open session the keys of `laid`. Live built-in bindings (such as Jumble grip-adjusted twist specs) are
/// matched by their place `(context, sequence, destination)` and built-in origin so their live arguments are preserved
/// without duplicating them; registered tool bindings are preserved by origin (`tool.*`).
fn rebind(shell: &mut ShellHost, laid: &Laid) -> Result<(), Failure> {
    shell.drain_keys()?;
    let Some(turns) = shell.turns.as_mut() else { return Ok(()) };
    let puzzle = turns.puzzle();
    let live = turns.bindings();
    let mut specs = laid.router[puzzle_index(puzzle)].clone();
    for spec in &mut specs {
        if is_tool_binding(spec) {
            continue;
        }
        if let Some(current) = live.iter().find(|existing| {
            !is_tool_binding(existing)
                && existing.context == spec.context
                && existing.sequence == spec.sequence
                && existing.destination == spec.destination
                && existing.command == spec.command
        }) {
            spec.args = current.args.clone();
        }
    }
    specs.extend(live.iter().filter(|spec| is_tool_binding(spec)).cloned());
    match specs == live {
        true => Ok(()),
        false => turns.rebind(specs).map_err(refuse),
    }
}

/// Puts `laid` in force and writes `prepared`, if there is anything to write, with the note that the session's last
/// change has had its turn, and keeps the answer for the window with `layout`, the one to show, if any. When the write
/// fails before it is published, the keys and the look go back.
fn write(
    shell: &mut ShellHost,
    prepared: Option<Prepared>,
    laid: Laid,
    layout: Option<&Value>,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), CommitFault> {
    let not_written = |failure| CommitFault::new("not-written", "no", failure);
    // The session's keys first: when the router refuses them, nothing is written.
    rebind(shell, &laid).map_err(not_written)?;
    let answer = showing(answer(&laid), layout);
    let last = last(shell);
    let prepared = prepared.map(|prepared| match &last {
        Some((session, step)) => prepared.after(session, &step.digest()),
        None => prepared,
    });
    let overlay = held(shell)?;
    let before = overlay.laid.replace(laid);
    let store = overlay.store.as_mut().zip(prepared);
    let written = store.map_or(Ok(()), |(store, prepared)| store.commit_with_hook(prepared, hook));
    // Once the new overlay is published on disk, the live keys and the laid state stay aligned with the disk.
    if written.as_ref().map_or_else(|error| error.published, |()| true) {
        overlay.keep(answer);
    } else if let Some(before) = before {
        rebind(shell, &before).map_err(not_written)?;
        held(shell)?.laid = Some(before);
    }
    Ok(written?)
}

/// Whether what was to be written is in force, although the final folder sync may have failed.
fn in_force(written: &Result<(), CommitFault>) -> bool {
    written.as_ref().map_or_else(|fault| fault.published, |()| true)
}

/// Answers what the window takes over now.
fn hand_over(shell: &mut ShellHost) -> Result<(), Failure> {
    if let Some(answer) = held(shell)?.take() {
        shell.answer = answer.canonical();
    }
    Ok(())
}

/// The open session, by its name, and its last change of the customisations.
fn last(shell: &mut ShellHost) -> Option<(String, OverlayStep)> {
    let layer = layer(shell)?;
    Some((layer.revision().session.clone(), layer.overlay_step()?.clone()))
}

/// The settings in force, with one entry for each place; none while they are not in use ([`Overlay::settings`]).
fn settings(shell: &mut ShellHost) -> Option<File> {
    let twice =
        |overlay: &Overlay| overlay.laid.as_ref()?.dropped.iter().any(|one| one.code == "duplicate").then_some(());
    let tools = shell.overlay.as_ref().and_then(twice).map(|()| live_tools(shell)).unwrap_or_default();
    shell.overlay.as_ref()?.settings(|| tools)
}

/// Where the open session's last change of the customisations stands; none for a session without one, and while the
/// customisations are not in use. Every fact that this rests on is in the journal, in the file and its notes, or in how
/// the settings are laid now, but for what this very run did.
fn recorded(shell: &mut ShellHost) -> Option<Recorded> {
    let now = content(&settings(shell)?);
    let opened = layer(shell)?;
    if let Some(error) = opened.recovery() {
        return Some(Recorded::Unknown { fate: error.code == code::COMMIT_FATE });
    }
    let instance = Arc::clone(opened.instance());
    let (session, step) = last(shell)?;
    let overlay = shell.overlay.as_ref()?;
    let is_last = |at: &Arc<()>, one: &OverlayStep| Arc::ptr_eq(at, &instance) && *one == step;
    let failed = overlay.behind.as_ref().filter(|(at, one, _)| is_last(at, one)).map(|(_, _, reason)| reason.clone());
    let delivered = overlay.delivered.as_ref().is_some_and(|(at, one)| is_last(at, one));
    let (store, laid) = (overlay.store.as_ref()?, overlay.laid.as_ref()?);
    let one = Box::new(step.clone());
    if step.to() == now {
        let left = without_effect(laid, store.overlay(), &step).into_iter();
        let mut left: Vec<(String, String)> = left.map(|(entry, reason)| (entry.field, reason)).collect();
        // This run could not put it in force, although the file has it.
        if let Some(reason) = failed.filter(|_| left.is_empty()) {
            left.extend(step.parts().keys().map(|part| (part.clone(), reason.clone())));
        }
        let shows = step.parts().contains_key(LAYOUT_IN_USE);
        return Some(if !left.is_empty() {
            Recorded::Incomplete(one, left)
        } else if shows && !delivered && !store.shown(&session, &step.digest()) {
            Recorded::Unconfirmed(one)
        } else {
            Recorded::Published
        });
    }
    if step.from() != now {
        return Some(failed.map_or(Recorded::Other, |reason| Recorded::Pending(one, Some(reason))));
    }
    Some(match store.noted(&session, &step.digest()) {
        Noted::Settled if failed.is_none() => Recorded::Other,
        Noted::Unclear(reason) => Recorded::Unclear(one, failed.unwrap_or_else(|| reason.to_owned())),
        _ => Recorded::Pending(one, failed),
    })
}

/// Refuses while a recorded change waits for the overlay file, and while the journal's fate is not known.
fn nothing_pending(shell: &mut ShellHost) -> Result<(), CommitFault> {
    match recorded(shell) {
        Some(Recorded::Pending(..)) => Err(CommitFault::new("behind", "no", refuse(BEHIND))),
        Some(Recorded::Unknown { fate: true }) => Err(CommitFault::new("unknown", "no", refuse(UNKNOWN))),
        _ => Ok(()),
    }
}

/// The recorded change that is not in force, or not as a whole, and may be put in force again.
fn pending(shell: &mut ShellHost) -> Result<Box<OverlayStep>, CommitFault> {
    match recorded(shell) {
        Some(Recorded::Unknown { fate }) => {
            Err(CommitFault::new("unknown", "unknown", refuse(if fate { UNKNOWN } else { UNREAD })))
        }
        recorded => recorded
            .and_then(Recorded::again)
            .ok_or_else(|| CommitFault::new("stale", "no", refuse("no change waits to be applied again"))),
    }
}

/// What the state tells of the change `one`, which waits: what the preview of a retry shows, also for a change that
/// cannot be applied again now.
fn waiting(shell: &mut ShellHost, one: &OverlayStep) -> Value {
    let tools = live_tools(shell);
    let now = settings(shell);
    let lists = shell.overlay.as_ref().zip(now).and_then(|(overlay, now)| {
        let next = with_parts(&now, one.parts()).ok()?;
        overlay.lists(&next, &overlay.over(&next, &tools).ok()?).ok()
    });
    let [changes, stored] = lists.unwrap_or([("changes", Value::Null), ("stored", Value::Null)]);
    let step = match one.back {
        true => "undo",
        false if one.order == one.action => "change",
        false => "redo",
    };
    let (name, source) = (text(&one.change.run.entry), text(&one.change.run.module));
    let waiting = json::object([("name", name), ("source", source), ("step", text(step)), changes, stored]);
    showing(waiting, one.parts().get(LAYOUT_IN_USE))
}

/// Tells the open session which settings are in force, and whether its last change is missing there.
fn tell(shell: &mut ShellHost) {
    let now = settings(shell).as_ref().map(content);
    let behind = matches!(recorded(shell), Some(Recorded::Pending(..)));
    if let Some(layer) = layer(shell) {
        layer.set_overlay(now, behind);
    }
}

/// Tells the session which settings are in force, once some were put in force: the session's last change, when
/// `delivered`, or a file that takes its place.
fn settled(shell: &mut ShellHost, delivered: Option<&OverlayStep>) {
    let last = place(shell).zip(delivered).map(|(at, one)| (at.instance, one.clone()));
    if let Some(overlay) = shell.overlay.as_mut() {
        (overlay.delivered, overlay.behind) = (last, None);
    }
    tell(shell);
}

/// Keeps why `step`, the session's last change, is not in force, and tells the session of it.
fn failed(shell: &mut ShellHost, step: &OverlayStep, reason: &str) {
    let at = place(shell).map(|place| (place.instance, step.clone(), reason.to_owned()));
    if let Some(overlay) = shell.overlay.as_mut() {
        overlay.behind = at;
    }
    tell(shell);
}

/// What `one` makes of the settings in force, checked as a new change is ([`step()`]), or why the whole of it cannot be
/// put in force now.
fn following(shell: &mut ShellHost, one: &OverlayStep) -> Result<(File, Laid), Failure> {
    let tools = live_tools(shell);
    let overlay = held(shell)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    step(&with_tools(product, &tools), overlay.store()?.overlay(), one).map_err(refuse)
}

/// Publishes a durable step, the session's last: the overlay file, unless it holds the settings already, with the keys
/// and the look, or nothing at all, and then the step waits with the reason. With `reviewed` the file is the one that
/// the solver reviewed.
fn publish(
    shell: &mut ShellHost,
    one: &OverlayStep,
    reviewed: Option<Prepared>,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), CommitFault> {
    let now = settings(shell).as_ref().map(content);
    let ready = following(shell, one).and_then(|(next, laid)| {
        let store = held(shell)?.store()?;
        let prepared = match reviewed {
            _ if now.as_deref() == Some(one.to()) => None,
            Some(reviewed) if *reviewed.overlay() == next => Some(reviewed),
            Some(_) => return Err(refuse("the change is not the one that you reviewed any more; prepare it again")),
            None => Some(store.prepare(next).map_err(refuse)?),
        };
        Ok((prepared, laid))
    });
    let layout = one.parts().get(LAYOUT_IN_USE);
    let written = ready.map_err(CommitFault::from);
    let written = written.and_then(|(prepared, laid)| write(shell, prepared, laid, layout, hook));
    if in_force(&written) {
        settled(shell, Some(one));
        return written.map_err(|fault| CommitFault { recorded: "yes", ..fault });
    }
    written.map_err(|CommitFault { failure, .. }| {
        let reason = reason(&failure);
        failed(shell, one, reason);
        let stands = recorded(shell).map_or("pending", |recorded| recorded.told().0);
        let detail = format!("the change is in this session's history, but not in your customisations yet: {reason}");
        CommitFault::new("not-written", stands, refuse(detail))
    })
}

/// Tells the open session which settings are in force, and publishes the step that a layout undo or redo made since the
/// last call, keeping the answer for the window ([`publish`]). In safe mode, and before the overlay is laid, the session
/// is told of none, and nothing is published; neither is it while the journal's fate is not known.
fn settle(shell: &mut ShellHost) -> Result<(), CommitFault> {
    tell(shell);
    if !layer(shell).is_some_and(|layer| layer.overlay_waits()) {
        remind(shell);
        return Ok(());
    }
    // The posted keys come first, so that none comes between the step and its settings.
    shell.drain_keys()?;
    let used = settings(shell).is_some();
    let settled = layer(shell).filter(|layer| layer.recovery().is_none());
    match settled.and_then(CommandLayer::take_overlay_step).filter(|_| used) {
        Some(one) => publish(shell, &one, None, &mut |_| Ok(())),
        None => Ok(()),
    }
}

/// Shows the window the layout of the last change again, while the window has not said that it shows it
/// ([`Recorded::Unconfirmed`]).
fn remind(shell: &mut ShellHost) {
    let Some(Recorded::Unconfirmed(step)) = recorded(shell) else { return };
    let Some(overlay) = shell.overlay.as_mut() else { return };
    if let Some(laid) = &overlay.laid {
        let answer = showing(answer(laid), step.parts().get(LAYOUT_IN_USE));
        overlay.unseen = Some(answer);
    }
}

/// Records a script's change in the session, once the solver has confirmed it. An answer that is not a durable
/// completion publishes nothing; a change that was refused or rolled back stays for another press ([`NOT_RECORDED`]).
fn record(shell: &mut ShellHost, staged: &Staged) -> Result<OverlayStep, CommitFault> {
    let gone = || refuse("no session is open");
    let turns = shell.turns.as_mut().ok_or_else(gone)?;
    let open = turns.layer().map_err(|_| gone())?;
    let stale = |message: String| CommitFault::new("stale", "no", refuse(message));
    open.approve_customisation(&staged.reference).map_err(|error| stale(error.detail))?;
    let receipt = turns.invoke(staged.row, staged.args.clone());
    shell.reconcile();
    let not_recorded = |detail: &str| {
        let message = format!("the change was not recorded, so your customisations stay as they are: {detail}");
        CommitFault::new(NOT_RECORDED, "no", refuse(message))
    };
    match receipt.map_err(|error| not_recorded(&error))?.status {
        Status::Completed(_) => {}
        Status::Refused(error) | Status::Failed(error) => return Err(not_recorded(&error.detail)),
        _ => {
            let message = "it is not known whether the change was recorded, so your customisations stay as they are";
            return Err(CommitFault::new("unknown", "unknown", refuse(message)));
        }
    }
    let recorded = layer(shell).ok_or_else(gone)?.take_overlay_step();
    recorded.ok_or_else(|| refuse("the change is not in the session's history").into())
}

/// Commits preview `id` with an optional write-step hook for crash and sync-failure testing. The answer is
/// [`m6h_overlay_commit`]'s, for a failure too.
pub fn commit_with_hook(
    shell: &mut ShellHost,
    id: u64,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), Failure> {
    let Err(fault) = carry_out(shell, id, hook) else { return hand_over(shell) };
    let in_force = if fault.published { held(shell)?.take() } else { None };
    shell.answer = fault.told(in_force).canonical();
    Err(fault.failure)
}

/// Puts the preview `id` in force, which ends it, unless the journal did not take its change ([`NOT_RECORDED`]).
fn carry_out(
    shell: &mut ShellHost,
    id: u64,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), CommitFault> {
    let shown = held(shell)?.prepared.take_if(|shown| shown.id == id);
    shell.drain_keys()?;
    settle(shell)?;
    let (current_tools, current_place) = (live_tools(shell), place(shell));
    // Only the change of a retry is in the history already, if it is still the one that waits there.
    let stands = match (shown.as_ref().map(|shown| &shown.way), recorded(shell)) {
        (Some(Way::Retry(one)), Some(recorded)) => {
            let word = recorded.told().0;
            match recorded.again().as_ref() == Some(one) {
                true => word,
                false => "no",
            }
        }
        _ => "no",
    };
    let stale = |message: &str| CommitFault::new("stale", stands, refuse(message));
    let shown = shown.ok_or_else(|| stale("this is not the last preview"))?;
    if current_place != shown.place {
        return Err(stale("the open session changed after this preview was made; prepare it again"));
    }
    if current_tools != shown.tools {
        let replaced = LiveTools { modules: shown.tools.modules.clone(), ..current_tools } == shown.tools;
        return Err(stale(match replaced {
            true => "a module of this session was replaced after this preview was made; prepare it again",
            false => "registered tool bindings changed after this preview was made",
        }));
    }
    let one = match &shown.way {
        Way::File => {
            nothing_pending(shell)?;
            let laid = held(shell)?.over(shown.prepared.overlay(), &current_tools)?;
            let written = write(shell, Some(shown.prepared), laid, None, hook);
            if in_force(&written) {
                settled(shell, None);
            }
            return written;
        }
        Way::Script(staged) => {
            nothing_pending(shell)?;
            held(shell)?.store()?.check(&shown.prepared)?;
            match record(shell, staged) {
                Ok(step) => step,
                Err(fault) => {
                    held(shell)?.prepared = (fault.code == NOT_RECORDED).then_some(shown);
                    return Err(fault);
                }
            }
        }
        Way::Retry(one) => match pending(shell)? == *one {
            true => OverlayStep::clone(one),
            false => return Err(stale("no change waits to be applied again")),
        },
    };
    publish(shell, &one, Some(shown.prepared), hook)
}

/// Opens the overlay in `folder` (UTF-8, `folder_len` bytes), a folder of the user zone that need not exist, once in the
/// handle's life. A file that cannot be used is set aside in that folder, and the call still succeeds. With `safe_mode`
/// not 0 nothing is read or written there, and every later write is refused. Answers as [`m6h_overlay_state`],
/// delivering any damage notice once.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `folder` points to `folder_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_open(
    handle: *mut ShellHost,
    folder: *const u8,
    folder_len: usize,
    safe_mode: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let folder = Path::new(utf8(folder, folder_len, "overlay folder")?);
            let overlay = held(shell)?;
            if overlay.store.is_some() {
                return Err(refuse("the overlay is open already"));
            }
            overlay.store = Some(Store::open(folder, safe_mode != 0));
            shell.answer = overlay.state(None, Value::Null, None).canonical();
            Ok(())
        })
    }
}

/// What the handle knows now ([`crate::m6h_answer`]): `{"version", "safe_mode", "file", "line", "overlay", "digest",
/// "kernel", "recorded", "reason", "no_effect", "pending", "applied", "fault"}`.
/// `file` is `not-open`, `safe-mode`, `none`, `used` or `set-aside`; `line` is the sentence to say once, or null after it
/// has been delivered; `overlay` is the overlay in force as its file has it; `digest` is the laid result's, null before
/// [`m6h_overlay_lay`]; `kernel` is `{"state", "part"}` with the state `checking`, `checked`, `unlisted` (a development
/// checkout) or `changed`, and the changed part. The call does not wait for that check, only for the posted keys that are
/// being routed, as every call that reads the session does, and for all of them when it has a step to publish.
///
/// The call also publishes the step that a layout undo or redo made since the last one. `applied` is what the window
/// takes over, as the answer of [`m6h_overlay_commit`]: what this call, or another one that could not say so, put in
/// force since the window was last told; otherwise null. `recorded` tells of the last change of the customisations in the
/// open session's history, and `reason` says why it is as it is, or is null:
///
/// | recorded | what it says |
/// |---|---|
/// | null | there is no change, or the customisations are not in use |
/// | `published` | the file has the change, and all of it is in force |
/// | `incomplete` | the file has it, but the entries in `no_effect` are not in force, as `dropped` says too |
/// | `unconfirmed` | the program was started again since the change, and the window has not said that it shows its layout; `applied` has everything with that layout each time, until [`m6h_overlay_shown`] |
/// | `pending` | the change is not in force; `reason` is null when this run did not try it yet |
/// | `other` | a later change took its place in the file |
/// | `unknown` | the journal cannot say which change is the last, or the file is as before the change and nothing says why |
///
/// `no_effect` lists `{"place", "reason"}` by the file's own fields, and `layout` for the layout that the change shows; it
/// is empty for every other word than `incomplete`. Only `pending`, and `unknown` while the fate of a journal write of
/// this run is open, hold other changes back. A retry takes a change that is `pending`, `incomplete` or, when the journal
/// is read to its end, `unknown`. `fault` is the sentence for what went wrong when this call published a step: the change
/// is then `pending` or `incomplete`, or `published` when only the final folder sync failed.
///
/// `pending` tells of the change that waits for as long as it does, and is null otherwise:
/// `{"name", "source", "step", "changes", "stored"}`. `name` is the entry that asked for the change and `source` its
/// module; `step` is `change`, or `undo` or `redo` when that step of it waits. The two lists, and `layout` when the step
/// shows one, are the ones that [`m6h_overlay_preview`] answers for a retry; they are there also when the change cannot be
/// applied again now, and null for a change that this program cannot read. Nothing is prepared by it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.settle_keys(true)?;
            tell_state(shell)
        })
    }
}

fn tell_state(shell: &mut ShellHost) -> Result<(), Failure> {
    let fault = settle(shell).err().map(Failure::from);
    let recorded = recorded(shell);
    let pending = match &recorded {
        Some(Recorded::Pending(one, _)) => waiting(shell, one),
        _ => Value::Null,
    };
    shell.answer = held(shell)?.state(recorded.as_ref(), pending, fault.as_ref()).canonical();
    Ok(())
}

/// The window says that it shows the layout `layout` (UTF-8, `layout_len` bytes: its id) now, after an answer that has a
/// `layout`. When the open session's last change shows that one and is in force, this is noted beside the overlay file,
/// so that no later start shows it again; another layout confirms nothing. Answers as [`m6h_overlay_state`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `layout` points to `layout_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_shown(handle: *mut ShellHost, layout: *const u8, layout_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.settle_keys(true)?;
            let layout = utf8(layout, layout_len, "layout")?;
            let now = settings(shell).as_ref().map(content);
            let step = last(shell).filter(|(_, step)| {
                step.parts().get(LAYOUT_IN_USE).and_then(Value::as_str) == Some(layout)
                    && now.as_deref() == Some(step.to())
            });
            if let Some((session, step)) = step {
                held(shell)?.store()?.confirm_shown(&session, &step.digest()).map_err(refuse)?;
            }
            tell_state(shell)
        })
    }
}

/// Lays the overlay over `product` (UTF-8, `product_len` bytes: the product's description, `magic600-overlay-product`)
/// and gives an open session its keys. Without an open overlay, or in safe mode, the result is the product. Answers
/// `{"version", "digest", "layouts", "keymap", "look", "dropped"}` ([`crate::m6h_answer`]): `layouts` is a whole
/// `magic600-design-workspaces` document, `keymap` a `magic600-design-keymap` override of the shipped keys, `look` the
/// theme values by the stored appearance's names, and `dropped` each entry that is not in force as
/// `{"place", "code", "message"}`. The answer has `layout` too, the id of the layout to show, when a step of the layout
/// history shows one that the window was not told of.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `product` points to `product_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_lay(handle: *mut ShellHost, product: *const u8, product_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.drain_keys()?;
            let product = utf8(product, product_len, "product description")?;
            let mut product = Product::parse(product.as_bytes())
                .map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the product description: {fault}")))?;
            product.router = [Puzzle::JumbleOff, Puzzle::JumbleOn].map(turns::specs).to_vec();
            let tools = live_tools(shell);
            let empty = File::default();
            let laid = lay(&with_tools(&product, &tools), held(shell)?.store.as_ref().map_or(&empty, Store::overlay));
            rebind(shell, &laid)?;
            let overlay = held(shell)?;
            overlay.keep(answer(&laid));
            (overlay.product, overlay.laid, overlay.prepared) = (Some(product), Some(laid), None);
            // What the file has is judged by how it is laid now, not by why it could not be put in force before.
            let now = settings(shell).as_ref().map(content);
            held(shell)?.behind.take_if(|(_, step, _)| now.as_deref() == Some(step.to()));
            // A step that cannot be published now stays pending, as the state says, with the reason.
            let _ = settle(shell);
            hand_over(shell)
        })
    }
}

/// Prepares a write of `overlay` (UTF-8, `overlay_len` bytes: a whole overlay file) in the place of any earlier preview,
/// and writes nothing. `*out_id` gets the preview's id. Answers
/// `{"version", "id", "digest", "changes", "stored", "look", "dropped"}` ([`crate::m6h_answer`]), each change as
/// `{"place", "before", "after"}` with null for nothing. `changes` is what changes in force. `stored` is what changes in
/// the overlay file, in force or not, by the file's own fields (`layouts.<id>`, `keymap.<context>.<key>`,
/// `tools.<tool>`, `theme.<name>`); each has a `reason` too, which says why the entry is not in force and is null for one
/// that is. `look` is every theme value that would then be in force, the changed ones and the others, as
/// [`m6h_overlay_lay`] answers them. An overlay that breaks the format answers [`M6H_E_INVALID_ARGUMENT`] with the place
/// of the fault.
///
/// Two other requests take the place of the overlay file (K2's package C2):
///
/// - `{"run": <the number of a completed run>, "layout": <the id of the layout in use>}` plans what that run staged
///   ([`completed`]) as one change of the open session, or refuses it all. A run of another session or of another opening
///   of this one, or of a version of its module that the session does not use any more, is refused. The preview is the way
///   in; [`m6h_overlay_commit`] is the solver's Apply. A request that says itself what a run asked for, in a field
///   `customisation`, is refused.
/// - `{"retry": true}` prepares the recorded change that [`m6h_overlay_state`] calls `pending`, `incomplete` or, when the
///   journal is read to its end, `unknown`, or refuses it with the reason why it still cannot be put in force.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `overlay` points to `overlay_len` readable bytes; `out_id`
/// is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_preview(
    handle: *mut ShellHost,
    overlay: *const u8,
    overlay_len: usize,
    out_id: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.drain_keys()?;
            settle(shell)?;
            let bytes = utf8(overlay, overlay_len, "overlay")?.as_bytes();
            let mut left = None;
            let (prepared, way) = match json::parse(bytes).ok().as_ref().and_then(Value::as_object) {
                Some(request) if request.contains_key("customisation") => return Err(refuse(NO_RUN)),
                Some(request) if request.contains_key("run") => script(shell, request)?,
                Some(request) if request.contains_key("retry") => retry(shell, request)?,
                _ => {
                    let file = File::parse(bytes);
                    let file = file.map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {fault}")))?;
                    nothing_pending(shell)?;
                    let (one, twice) = single(shell, &file)?;
                    left = twice;
                    (held(shell)?.store()?.prepare(one).map_err(refuse)?, Way::File)
                }
            };
            show(shell, prepared, way, left, out_id)
        })
    }
}

/// Prepares the way back to the overlay before the last write, as [`m6h_overlay_preview`] prepares a write.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_id` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_undo(handle: *mut ShellHost, out_id: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.drain_keys()?;
            settle(shell)?;
            nothing_pending(shell)?;
            let prepared = held(shell)?.store()?.undo().map_err(refuse)?;
            let (one, left) = single(shell, prepared.overlay())?;
            show(shell, prepared.with(one), Way::File, left, out_id)
        })
    }
}

/// `file` with one entry for each place, as every file is written, and what is left out of `file`, when that is not all
/// of it. A file cannot be told apart so before the overlay is laid; nothing is previewed then either.
fn single(shell: &mut ShellHost, file: &File) -> Result<(File, Option<Vec<Dropped>>), Failure> {
    let tools = live_tools(shell);
    let Ok(laid) = held(shell)?.over(file, &tools) else { return Ok((file.clone(), None)) };
    let one = one_each(file, &laid);
    let left = (one != *file).then_some(laid.dropped);
    Ok((one, left))
}

/// Plans what the run that `request` names staged as one change, and stages it in the open session. The operations and
/// their origin are the host's own record of the run ([`completed`]).
fn script(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let number = request.get("run").and_then(Value::as_i64).and_then(|number| u64::try_from(number).ok());
    let number = number.filter(|_| request.len() == 2).ok_or_else(|| malformed("expected the number of a run"))?;
    let layout = request.get(LAYOUT_IN_USE).and_then(Value::as_str);
    let layout = layout.ok_or_else(|| malformed("the layout in use is missing"))?;
    nothing_pending(shell)?;

    let (tools, at) = (live_tools(shell), place(shell).ok_or_else(|| refuse("no session is open"))?);
    let overlay = held(shell)?;
    let runs = overlay.runs.as_ref().filter(|(of, _)| *of == at);
    let done = runs.and_then(|(_, runs)| runs.get(&number));
    let done = done.ok_or_else(|| refuse("this run is not one of the open session; run it again"))?;
    in_use(&tools, done)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let store = overlay.store()?;
    let plan = plan(&with_tools(product, &tools), store.overlay(), layout, &done.operations, &done.run);
    let (plan, operations) = (plan.map_err(refuse)?, done.operations.clone());
    let prepared = store.prepare(plan.overlay).map_err(refuse)?;
    let layer = layer(shell).ok_or_else(|| refuse("no session is open"))?;
    let staged = layer.stage_customisation(&operations, plan.change).map_err(|error| refuse(error.detail))?;
    Ok((prepared, Way::Script(Box::new(staged))))
}

/// Prepares the recorded change that is not in force yet, or not as a whole.
fn retry(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    if request.len() != 1 || request.get("retry") != Some(&Value::Bool(true)) {
        return Err((M6H_E_INVALID_ARGUMENT, "expected {\"retry\": true}".to_owned()));
    }
    let one = pending(shell)?;
    let (next, _) = following(shell, &one).inspect_err(|failure| failed(shell, &one, reason(failure)))?;
    Ok((held(shell)?.store()?.prepare(next).map_err(refuse)?, Way::Retry(one)))
}

/// Answers the preview of `prepared`, with the layout to show when the change names one, and with `left`
/// ([`Overlay::preview`]).
///
/// # Safety
///
/// `out_id` is null or writable.
unsafe fn show(
    shell: &mut ShellHost,
    prepared: Prepared,
    way: Way,
    left: Option<Vec<Dropped>>,
    out_id: *mut u64,
) -> Result<(), Failure> {
    if out_id.is_null() {
        return Err((M6H_E_INVALID_ARGUMENT, "a null preview id".to_owned()));
    }
    let layout = match &way {
        Way::File => None,
        Way::Script(staged) => staged.change.after.get(LAYOUT_IN_USE).cloned(),
        Way::Retry(one) => one.parts().get(LAYOUT_IN_USE).cloned(),
    };
    if !matches!(way, Way::Script(_)) {
        if let Some(layer) = layer(shell) {
            layer.drop_customisation();
        }
    }
    let (tools, place) = (live_tools(shell), place(shell));
    let (id, answer) = held(shell)?.preview(prepared, tools, place, way, left)?;
    shell.answer = showing(answer, layout.as_ref()).canonical();
    // SAFETY: the contract.
    unsafe { out_id.write(id) };
    Ok(())
}

/// Writes the preview `id` once the solver has confirmed it, puts it in force and answers as [`m6h_overlay_lay`], with
/// `layout`, the id of the layout to show, when a script's change names one. Any other id than the last preview's is
/// refused, and so is a file, a registered tool set, a module's version or a session that changed since, and a recorded
/// change that is not the one of the preview any more; the overlay in force then stays unless the write was already
/// published and only the final folder sync failed.
///
/// A call that does not simply succeed says in its answer ([`crate::m6h_answer`]) what became of the change:
/// `{"version", "code", "published", "recorded", "message"}`. The change is the preview's, or a layout undo's or redo's
/// that the call had to publish first.
///
/// - `published` says whether the settings are in use all the same. The answer then has every field of a success, too.
/// - `recorded` says where the change stands: `yes`, in the session's history and in use; `pending`, in the history and
///   not in use, so [`m6h_overlay_state`] tells of it; `no`, not in the history, as every change that is not a script's;
///   and `unknown`, when the journal cannot say.
/// - `message` is the sentence for the solver, which [`crate::m6h_last_error`] has with the refusal's code before it.
/// - `code` is one of these; only `not-recorded` leaves the preview for another press, and every other one ends it.
///
/// | code | what happened |
/// |---|---|
/// | `not-synced` | the file is in use, but the final folder sync failed, so it may not survive a power cut |
/// | `not-recorded` | the session's journal refused the change or took it back; the file is as it was |
/// | `not-written` | the file is as it was: it could not be written, or not all of the change can be put in force |
/// | `stale` | there is no such preview, or what it was made over changed since: the file, the session or its modules |
/// | `behind` | an earlier change is `pending` and comes first |
/// | `unknown` | the fate of a journal write is not known, so nothing is written until the session is opened again |
/// | `refused` | anything else, such as a session that was lost |
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_commit(handle: *mut ShellHost, id: u64) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| commit_with_hook(shell, id, &mut |_| Ok(()))) }
}
