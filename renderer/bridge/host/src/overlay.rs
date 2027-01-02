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
//! - Only Apply or live undo/redo may publish settings, after the session's journal is durable. A layout choice
//!   alone needs no publication. Reopening never issues a write.
//! - Refresh the whole lay and its bindings before comparing the journal with the file. Only the session folder
//!   holds a selection receipt. A reopened choice repeats until its delivery token is acknowledged.
//! - Previews and job launches belong to one opening and epoch.
//! - A key has one entry in one context. Of two in a file by hand one counts; the other one is among the dropped entries
//!   with the code `duplicate`, and the next write leaves it out.
//!
//! The solver's own copies of shipped modules (K2's package C3b) are listed, made, checked and kept by
//! [`m6h_overlay_copies`] ([`copies`]). One takes the place of its shipped module by an entry of the overlay, which goes the
//! way of every other change.
//!
//! The answers are JSON ([`crate::m6h_answer`]) with `version` [`OVERLAY_VERSION`]. A fault of the overlay's own is in an
//! answer or in a refusal's message, which name files and never a folder. The exports' C# declarations belong in
//! `HostLibrary.Overlay.cs`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_command::customisation::{FilterAsk, KeysInForce, Operation, Origin, OverlayStep, Run, Staged};
use c600_command::keys::keymap::bindable;
use c600_command::{code, CommandLayer, Direction, Status, Table};
use c600_input::{BindingSpec, ChordIntent};
use c600_kernel::json::{self, Value};
use c600_kernel::parallel::Background;
use c600_kernel::Kernel;
use c600_overlay::file::Selection;
use c600_overlay::kernel::{check, Changed, Verified};
use c600_overlay::{
    changes, content_for, lay, one_each, plan, sets, settings, step, stored_changes, with_parts, without_effect,
    Binding, CommitError, Dropped, Found, Laid, Layout, Overlay as File, Prepared, Product, Store, WriteStep,
    LAYOUT_IN_USE,
};
use c600_session::JournalStore;

use crate::results::{refused, Refusal};
use crate::turns::{self, Puzzle};
use crate::{evidence, utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

mod copies;
mod keys;
pub(crate) mod practice;

pub(crate) use copies::{file_of, leans, write_ends, Ended, Lean, Permits};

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
const UNKNOWN: &str =
    "it is not known whether the last change in this session was recorded; reopen to read its history";
/// Why no change is applied again in a session whose journal is not read to its end.
const UNREAD: &str = "this session's history cannot be read to its end, so it is not known which change is its last";

/// Why the last change is not said to be in use as a whole after a restart, although everything else of it is.
const UNCONFIRMED: &str = "this change is recorded, but it is not confirmed that its layout is shown";
/// Why no one but the host says what a run asked for.
const NO_RUN: &str =
    "a change of your customisations comes from a run that this program made itself, and is asked for by the run's number";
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
    /// The digest that the solver was shown.
    digest: String,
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
    /// A script's change, or a set of keys that is read in, goes through the session's journal first.
    Script(Box<Staged>),
    /// The solver reviewed a new application of this recorded step.
    Retry(Box<OverlayStep>),
}

/// One answer about the present file. A selection may be owed alongside any of these.
enum Recorded {
    InUse,
    Incomplete(Box<OverlayStep>, Vec<(String, String)>),
    Pending(Box<OverlayStep>, String),
    Other,
    Unknown(String),
    Unconfirmed,
}

impl Recorded {
    fn told(&self) -> (&'static str, Option<String>) {
        match self {
            Self::InUse => ("in-use", None),
            Self::Incomplete(_, left) => {
                let reasons: Vec<&str> = left.iter().map(|(_, reason)| reason.as_str()).collect();
                ("incomplete", Some(reasons.join("; ")))
            }
            Self::Pending(_, why) => ("pending", Some(why.clone())),
            Self::Other => ("other", None),
            Self::Unknown(why) => ("unknown", Some(why.clone())),
            Self::Unconfirmed => ("unconfirmed", Some(UNCONFIRMED.into())),
        }
    }

    fn again(&self) -> Option<&OverlayStep> {
        match self {
            Self::Pending(step, _) | Self::Incomplete(step, _) => Some(step),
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
        verified.read_verified("twist menu", path).map(Some).map_err(|Changed { part, message }| {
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

/// Only the current selection in this opening can be acknowledged.
struct Delivery {
    at: Place,
    order: u64,
    token: String,
    repeat: bool,
}

struct Owed {
    at: Place,
    order: u64,
    id: String,
    receipt: io::Result<Selection>,
}

#[derive(Default)]
struct Observation {
    recorded: Option<Recorded>,
    owed: Option<Owed>,
    unreadable: Option<String>,
    fault: Option<CommitFault>,
}

/// The overlay a handle holds.
#[derive(Default)]
pub struct Overlay {
    checked: Arc<OnceLock<Result<Option<Verified>, Changed>>>,
    checking: Arc<Mutex<Option<Background<()>>>>,
    store: Option<Store>,
    /// The solver's own customisations, while those of a practice copy are in force ([`practice::enter`]).
    account: Option<Box<practice::Theirs>>,
    product: Option<Product>,
    laid: Option<Laid>,
    prepared: Option<Shown>,
    previews: u64,
    delivery: Option<Delivery>,
    /// The session, and the checked version of each module that it uses ([`activated`]).
    modules: Option<(Arc<()>, BTreeMap<String, Active>)>,
    /// The session, and what its completed runs staged, by their numbers ([`completed`]).
    runs: Option<(Place, BTreeMap<u64, Completed>)>,
    /// The number of the last completed run. No number is used twice, whatever the session.
    last_run: u64,
    /// A lay for the window, with the opening that issued it for a live step, if any.
    unseen: Option<Option<Place>>,
    judged: copies::Judged,
    /// The requests about the copies that a thread does beside the frame.
    jobs: copies::Jobs,
    /// What the solver must be told once of the archive of the copies ([`copies::mended`]).
    mended: Option<String>,
    /// The keys in force for the rows of a set of keys, and the sets that were checked ([`keys`]).
    keys: keys::Keys,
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
    let build =
        resolved.as_deref().and_then(Path::parent).or_else(|| assets.parent()).map(PathBuf::from).unwrap_or_default();
    let checked = Arc::clone(&overlay.checked);
    let job = Background::start("m6h-kernel-check", move || {
        let _ = checked.set(check(&build, product));
    });
    *overlay.checking.lock().unwrap_or_else(PoisonError::into_inner) = Some(job);
    Ok(overlay)
}

/// The check of the kernel's files of one [`Overlay`], for a thread that must not hold the overlay while it waits.
pub(crate) struct Check {
    checked: Arc<OnceLock<Result<Option<Verified>, Changed>>>,
    checking: Arc<Mutex<Option<Background<()>>>>,
}

/// `overlay`'s check, which [`Check::gate`] waits for.
pub(crate) fn check_of(overlay: &Overlay) -> Check {
    Check { checked: Arc::clone(&overlay.checked), checking: Arc::clone(&overlay.checking) }
}

/// Waits for the check of the kernel's files, and returns a [`Gate`] proof on success or refuses when a file changed
/// or when the check did not finish.
pub fn gate(overlay: &Overlay) -> Result<Gate, Refusal> {
    check_of(overlay).gate()
}

impl Check {
    /// [`gate`].
    pub(crate) fn gate(&self) -> Result<Gate, Refusal> {
        if let Some(job) = self.checking.lock().unwrap_or_else(PoisonError::into_inner).take() {
            job.join();
        }
        match self.checked.get() {
            Some(Ok(verified)) => Ok(Gate { verified: verified.clone(), owner: Arc::clone(&self.checked) }),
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

/// The keys that the open session's own programs brought with them: its live tool bindings that `overlay` did not lay.
fn registered(turns: &turns::Turns, overlay: Option<&Overlay>) -> Vec<BindingSpec> {
    let laid = overlay.and_then(|overlay| overlay.laid.as_ref());
    let laid = laid.map_or(&[][..], |laid| &laid.router[puzzle_index(turns.puzzle())]);
    turns.bindings().iter().filter(|spec| is_tool_binding(spec) && !laid.contains(spec)).cloned().collect()
}

/// A program that brings the key `chord` with it goes before the customisations that give `chord` to another one: their
/// key leaves the router, and the next read of the state says that it is not in force.
pub(crate) fn make_way(shell: &mut ShellHost, chord: &str) -> Result<(), Failure> {
    shell.drain_keys()?;
    let (Some(turns), Some(asked)) = (&shell.turns, ChordIntent::parse(chord)) else { return Ok(()) };
    let kept = registered(turns, shell.overlay.as_ref());
    let stays =
        |spec: &&BindingSpec| !is_tool_binding(spec) || spec.sequence[..] != [asked.clone()] || kept.contains(spec);
    let specs: Vec<BindingSpec> = turns.bindings().iter().filter(stays).cloned().collect();
    let gone = specs.len() < turns.bindings().len();
    install(shell, gone.then_some(specs))
}

/// A program has registered a row: the key that the customisations give it goes to the router with it, and the next read
/// of the state tells the window. The row stands also where the file cannot be read now; that read says why.
pub(crate) fn came(shell: &mut ShellHost) {
    let _ = refresh(shell, None);
}

/// A row that saves or compares the solver's own keys is about to run: it gets the keys that are in force now, also when
/// the window has not asked for the state since the session opened or since another window wrote the file. Where they
/// cannot be read now, the row says that there are none.
pub(crate) fn keys_now(shell: &mut ShellHost) {
    let _ = refresh(shell, None);
}

/// Whether the open session has registered a program whose key `laid` has and its router does not have yet.
fn unrouted(shell: &ShellHost, laid: &Laid) -> bool {
    shell.turns.as_ref().is_some_and(|turns| {
        let mut own = laid.router[puzzle_index(turns.puzzle())].iter().filter(|spec| is_tool_binding(spec));
        own.any(|spec| !turns.bindings().contains(spec))
    })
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
/// [`crate::programs::m6h_set_program`] calls it where it activates a module, and again whenever a newer approval
/// replaces the one before. A module whose rows are registered without an activation has no version here. It cannot fail,
/// since the module is active by then; without an open session there is nothing to tell.
pub fn activated(shell: &mut ShellHost, module: &str, closure: &str, reference: &str) {
    // A session that is lost on the way has no module either.
    let _ = shell.drain_keys();
    let Some(Place { instance, .. }) = place(shell) else { return };
    let Some(overlay) = shell.overlay.as_mut() else { return };
    let mut modules = overlay.modules.take().filter(|(at, _)| Arc::ptr_eq(at, &instance)).unwrap_or_default().1;
    modules.insert(module.to_owned(), Active { closure: closure.to_owned(), reference: reference.to_owned() });
    overlay.modules = Some((instance, modules));
}

/// A single host-owned launch record. The run keeps it with its job ([`crate::programs`]), and it goes into
/// [`completed`] only when that job succeeds.
#[derive(Clone)]
pub struct Launch {
    at: Place,
    reference: String,
}

impl Launch {
    /// The launch of a job in the session of `layer`, of a program whose check has `reference`.
    pub(crate) fn of(layer: &CommandLayer<JournalStore>, reference: &str) -> Launch {
        let at = Place { instance: Arc::clone(layer.instance()), epoch: layer.revision().epoch };
        Launch { at, reference: reference.to_owned() }
    }

    /// Whether the session of `layer` is still the opening and epoch of this launch.
    pub(crate) fn stands(&self, layer: &CommandLayer<JournalStore>) -> bool {
        Arc::ptr_eq(&self.at.instance, layer.instance()) && self.at.epoch == layer.revision().epoch
    }

    fn check(self, now: Option<Place>) -> Result<Self, Failure> {
        if now.as_ref() != Some(&self.at) {
            return Err(refuse("this job belongs to another opening or epoch; run it again"));
        }
        Ok(self)
    }
}

#[test]
fn a_new_epoch_invalidates_the_launch_even_in_the_same_opening() {
    let at = Place { instance: Arc::new(()), epoch: 1 };
    let next = Place { epoch: 2, ..at.clone() };
    let job = Launch { at, reference: String::new() };
    assert!(job.check(Some(next)).is_err());
}

/// Capture the active opening and epoch before dispatching the job.
pub fn launched(shell: &mut ShellHost, reference: &str) -> Result<Launch, Failure> {
    shell.drain_keys()?;
    let at = place(shell).ok_or_else(|| refuse("no session is open"))?;
    Ok(Launch { at, reference: reference.into() })
}

/// Keeps what a run of the solver's own program staged, once its job has completed in the open session, and answers the
/// number by which [`m6h_overlay_preview`] is asked for it. This is the one way in for a script's change.
///
/// `answer` is what the job answered, whole: `{"operations", "module", "entry", "author", "closure", "source",
/// "policy"}`, with the solver as its author. `reference` is the reference of the check of the version that ran, from
/// the host's own record of the job. The run is refused when that is not the version of the module that the session uses
/// ([`activated`]). It belongs to this opening of the session and its epoch, and ends with them.
///
/// [`crate::programs::m6h_program_result`] calls it once for a run that staged changes, and tells the window the number
/// with the run's result.
pub fn completed(shell: &mut ShellHost, answer: &Value, launch: Launch) -> Result<u64, Failure> {
    shell.drain_keys()?;
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let mut run = answer.as_object().ok_or_else(|| malformed("not what a run answers"))?.clone();
    let operations = run.remove("operations").ok_or_else(|| malformed("not what a run answers"))?;
    let operations = Operation::list(&operations).map_err(|message| malformed(&message))?;
    let (at, version, run) = own_run(shell, run, launch)?;
    let done = Completed { version, operations, run };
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

/// What a completed run of the solver's own program asked for.
pub enum Asked {
    /// Changes of the shell, by the number of [`completed`].
    Changes(u64),
    /// A filter. Nothing is staged for it here: the window presses the filter's own button for the solver, who applies
    /// what it shows.
    Filter(FilterAsk),
}

/// Takes what a run asked for. `answer` and `launch` are [`completed`]'s, and so is the refusal of a run of another
/// version, opening or epoch.
pub fn asked(shell: &mut ShellHost, answer: &Value, launch: Launch) -> Result<Asked, Failure> {
    let mut run = answer.as_object().cloned().unwrap_or_default();
    let operations = run.remove("operations").unwrap_or(Value::Null);
    match FilterAsk::in_run(&operations).map_err(|message| (M6H_E_INVALID_ARGUMENT, message))? {
        None => completed(shell, answer, launch).map(Asked::Changes),
        Some(ask) => {
            shell.drain_keys()?;
            own_run(shell, run, launch).map(|_| Asked::Filter(ask))
        }
    }
}

/// The run that `run` names, with the opening and epoch that it belongs to and the version that ran. It is refused when
/// the session went on to another of them since.
fn own_run(
    shell: &mut ShellHost,
    run: BTreeMap<String, Value>,
    launch: Launch,
) -> Result<(Place, Active, Run), Failure> {
    let run = Run::from_json(&Value::Object(run));
    let unnamed = "the script's changes: the run of your own program that asks for them is not named whole";
    let run = run.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, unnamed.to_owned()))?;
    let Launch { at, reference } = launch.check(place(shell))?;
    let version = Active { closure: run.closure.clone(), reference };
    in_use(&live_tools(shell), &run, &version)?;
    Ok((at, version, run))
}

/// Refuses `run` when the session uses another version of its module, or none that the host knows.
fn in_use(tools: &LiveTools, run: &Run, version: &Active) -> Result<(), Failure> {
    match tools.modules.get(&run.module).is_some_and(|now| now.as_ref() == Some(version)) {
        true => Ok(()),
        false => {
            let module = &run.module;
            Err(refuse(format!("another version of {module} is in use since this run; run it again")))
        }
    }
}

/// What the open session's language modules have registered.
fn live_tools(shell: &mut ShellHost) -> LiveTools {
    let told = shell.overlay.as_ref().and_then(|overlay| overlay.modules.clone());
    let instance = place(shell).map(|place| place.instance);
    let versions = told.filter(|(at, _)| instance.is_some_and(|instance| Arc::ptr_eq(at, &instance)));
    let modules =
        versions.into_iter().flat_map(|(_, versions)| versions).map(|(module, now)| (module, Some(now))).collect();
    let Some(turns) = shell.turns.as_mut() else { return LiveTools::default() };
    let keys = registered(turns, shell.overlay.as_ref());
    tools_of(turns, keys, modules)
}

/// What the language modules of the session `turns` have registered: their `keys`, and beside the checked versions in
/// `modules` the others.
fn tools_of(
    turns: &mut turns::Turns,
    keys: Vec<BindingSpec>,
    mut modules: BTreeMap<String, Option<Active>>,
) -> LiveTools {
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
        keys,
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

/// `specs`, the built-in key bindings of `puzzle`, with the overlay's changes. A session that opens has registered no
/// program yet: the key of one comes with its row ([`refresh`]).
pub fn specs(overlay: &Overlay, puzzle: Puzzle, specs: &[BindingSpec]) -> Result<Vec<BindingSpec>, Refusal> {
    practice::specs_for(overlay, None, puzzle, specs)
}

/// The keys of `puzzle` that `laid` gives the program's own rows.
fn built_in(laid: &Laid, puzzle: Puzzle) -> Vec<BindingSpec> {
    laid.router[puzzle_index(puzzle)].iter().filter(|spec| !is_tool_binding(spec)).cloned().collect()
}

impl Overlay {
    /// Whether the program runs in safe mode, which uses nothing of the solver's own.
    pub(crate) fn is_safe_mode(&self) -> bool {
        self.store.as_ref().is_some_and(|store| *store.found() == Found::SafeMode)
    }

    /// Puts `laid` in force. This is the one way for it, so that the private record of a run names each change of what is
    /// in force, and nothing else. `read` is false when the file could not be read and `laid` has nothing of it.
    fn enforce(&mut self, laid: Laid, read: bool) {
        self.tell(Some(&laid), read);
        self.laid = Some(laid);
    }

    /// Tells the private record what is in force from here on, and of which file.
    fn tell(&self, laid: Option<&Laid>, read: bool) {
        let Some(store) = &self.store else { return };
        let found = match store.found() {
            Found::SafeMode => 4,
            _ if !read => 3,
            Found::SetAside { name: Some(_), .. } => 2,
            // It could not be moved: it lies where it was.
            Found::SetAside { name: None, .. } => 3,
            Found::Used => 1,
            Found::None => 0,
        };
        let file = store.digest().filter(|_| read).unwrap_or_default();
        let (digest, left) = laid.map_or(("", 0), |laid| (laid.digest.as_str(), laid.dropped.len()));
        evidence::customised(digest, file, found, left);
    }

    fn store(&self) -> Result<&Store, Failure> {
        self.store.as_ref().ok_or_else(|| refuse("the overlay is not open"))
    }

    /// `product` with `tools`, and with what the program finds now of the copies that `file` names.
    fn with(&self, product: &Product, tools: &LiveTools, file: &File) -> Product {
        Product { copies: Some(self.copies(file)), ..with_tools(product, tools) }
    }

    /// `file` over the product with `tools` taking part in per-binding checks, or a refusal when not laid yet.
    fn over(&self, file: &File, tools: &LiveTools) -> Result<Laid, Failure> {
        self.product
            .as_ref()
            .map(|product| lay(&self.with(product, tools, file), file))
            .ok_or_else(|| refuse("the overlay is not laid yet"))
    }

    /// Keeps `prepared` as the one preview (pinned to `tools` and `place`) and answers what it changes against the state
    /// in force after refreshing the file and the session bindings. `left` is what is left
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
        self.prepared = Some(Shown { id: self.previews, prepared, digest: then.digest.clone(), tools, place, way });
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
        let file = self.store()?.overlay();
        let stored = stored_changes((file, now), (next, then)).into_iter().map(|change| {
            json::object([
                ("place", text(&change.place)),
                ("before", change.before),
                ("after", change.after),
                ("reason", change.reason.as_deref().map_or(Value::Null, text)),
            ])
        });
        Ok([("changes", Value::Array(changes.collect())), ("stored", Value::Array(stored.collect()))])
    }

    /// Combine the latest applied settings with the selection still owed
    /// in this opening. A recovery delivery repeats until confirmed.
    fn take(&mut self, view: &mut Observation) -> Result<Option<Value>, Failure> {
        let fresh = self.unseen.take();
        let Some(laid) = self.laid.as_ref() else { return Ok(None) };
        let plain = || fresh.as_ref().map(|_| answer(laid));
        let Some(owed) = view.owed.as_ref() else { return Ok(plain()) };
        if !laid.layouts.iter().any(|layout| layout.id == owed.id) {
            return Ok(fresh.map(|_| {
                let mut next = laid.clone();
                let message = format!("there is no layout {}", owed.id);
                next.dropped.push(Dropped { place: LAYOUT_IN_USE.into(), code: "unknown-layout", message });
                answer(&next)
            }));
        }
        let live = owed.receipt.is_ok() && fresh.as_ref().and_then(Option::as_ref) == Some(&owed.at);
        let delivery = match &mut self.delivery {
            Some(d) if d.at == owed.at && d.order == owed.order => {
                if !d.repeat && owed.receipt.is_ok() {
                    return Ok(plain());
                }
                d.repeat = !live;
                d
            }
            _ => self.delivery.insert(Delivery {
                at: owed.at.clone(),
                order: owed.order,
                token: crate::lifecycle::id()?,
                repeat: !live,
            }),
        };
        if delivery.repeat && matches!(view.recorded, Some(Recorded::InUse)) {
            view.recorded = Some(Recorded::Unconfirmed);
        }
        let mut out = showing(answer(laid), Some(&text(&owed.id)));
        if let Value::Object(fields) = &mut out {
            fields.insert("token".into(), text(&delivery.token));
        }
        Ok(Some(out))
    }

    /// `keymap` names the solver's own keys as they are now, for `file.keymap.export`; null while there are none to save.
    fn state(&mut self, view: &Observation, pending: Value, applied: Option<Value>, keymap: Value) -> Value {
        let unreadable = view.unreadable.is_some();
        let recorded = view.recorded.as_ref();
        let no_effect = recorded.map_or(Value::Array(Vec::new()), Recorded::no_effect);
        let (recorded, waits) = recorded.map(Recorded::told).map_or((None, None), |(word, why)| (Some(word), why));
        let lines = [self.store.as_mut().and_then(Store::take_notice), self.mended.take()];
        let line = lines.into_iter().flatten().reduce(|one, other| format!("{one} {other}"));
        let found = self.store.as_ref().map(Store::found);
        let file = match found {
            _ if unreadable => "unreadable",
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
            ("practice", Value::Bool(self.account.is_some())),
            ("file", text(file)),
            ("line", or_null(line.as_deref())),
            (
                "overlay",
                self.store.as_ref().filter(|_| !unreadable).map_or(Value::Null, |store| store.overlay().json()),
            ),
            ("base", or_null(self.store.as_ref().filter(|_| !unreadable).and_then(Store::digest))),
            ("digest", or_null(self.laid.as_ref().map(|laid| laid.digest.as_str()))),
            ("kernel", json::object([("state", text(kernel)), ("part", or_null(part))])),
            ("recorded", or_null(recorded)),
            ("reason", or_null(waits.as_deref())),
            ("no_effect", no_effect),
            ("pending", pending),
            ("keymap", keymap),
            ("fault", or_null(view.fault.as_ref().map(|f| reason(&f.failure)))),
            ("applied", applied.unwrap_or(Value::Null)),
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
/// without duplicating them; the bindings that the session's programs brought are preserved ([`registered`]).
fn bindings(shell: &mut ShellHost, laid: &Laid) -> Result<Option<Vec<BindingSpec>>, Failure> {
    shell.drain_keys()?;
    let Some(turns) = shell.turns.as_ref() else { return Ok(None) };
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
    specs.extend(registered(turns, shell.overlay.as_ref()));
    if specs == live {
        return Ok(None);
    }
    turns::checked(&specs).map_err(refuse)?;
    Ok(Some(specs))
}

/// The caller holds the host exclusively. Validate exactly the live map
/// we will install before allowing any settings to reach the disk.
fn write(
    shell: &mut ShellHost,
    prepared: Prepared,
    journalled: bool,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), CommitFault> {
    let tools = live_tools(shell);
    let laid = held(shell)?.over(prepared.overlay(), &tools)?;
    let bindings = bindings(shell, &laid)?;
    let live = shell.turns.as_ref().map(|turns| turns.bindings().to_vec()).unwrap_or_default();
    // A binding of the solver's that is new in the file and that the session's keys did not have. One that only gives a
    // shipped key back is neither.
    let taken = bindings.iter().flatten().any(|spec| !live.contains(spec));
    let at = if journalled { place(shell) } else { None };
    let store = held(shell)?.store.as_mut().ok_or_else(|| refuse("the overlay is not open"))?;
    let had = &store.overlay().keymap;
    let own = prepared.overlay().keymap.iter().filter(|own| !own.command.is_empty());
    let gave_key = own.into_iter().find(|own| taken && !had.contains(own)).map(|own| own.command.clone());
    let written = store.commit_with_hook(prepared, hook);
    if written.as_ref().map_or_else(|error| error.published, |()| true) {
        install(shell, bindings)?;
        if let Some(command) = gave_key {
            shell.gave_key = Some((shell.opening.clone(), command));
        }
        let overlay = held(shell)?;
        overlay.enforce(laid, true);
        overlay.unseen = Some(at.or_else(|| overlay.unseen.take().flatten()));
        let (stands, permits) = overlay.stands();
        shell.bench.stand(stands, permits);
    }
    Ok(written?)
}

fn install(shell: &mut ShellHost, specs: Option<Vec<BindingSpec>>) -> Result<(), Failure> {
    if let (Some(turns), Some(specs)) = (&mut shell.turns, specs) {
        turns.rebind(specs).map_err(refuse)?;
    }
    Ok(())
}

fn hand_over(shell: &mut ShellHost, mut view: Observation) -> Result<(), Failure> {
    if let Some(answer) = held(shell)?.take(&mut view)? {
        shell.answer = answer.canonical();
    }
    Ok(())
}

/// Refresh once before interpreting the journal or preparing a write. A failed
/// read keeps the applied settings. Only the first lay needs a fallback.
fn refresh(shell: &mut ShellHost, product: Option<Product>) -> Result<Observation, Failure> {
    shell.drain_keys()?;
    let tools = live_tools(shell);
    let overlay = held(shell)?;
    let unreadable = overlay.store.as_mut().and_then(|store| store.refresh().err());
    let base = product.as_ref().or(overlay.product.as_ref());
    if let Some(base) = base.filter(|_| unreadable.is_none() || overlay.laid.is_none()) {
        let empty = File::default();
        let file = overlay.store.as_ref().filter(|_| unreadable.is_none()).map_or(&empty, Store::overlay);
        let next = lay(&overlay.with(base, &tools, file), file);
        let changed = overlay.laid.as_ref() != Some(&next);
        if changed || unrouted(shell, &next) {
            let specs = bindings(shell, &next)?;
            install(shell, specs)?;
        }
        if changed {
            let overlay = held(shell)?;
            overlay.enforce(next, unreadable.is_none());
            overlay.unseen = Some(None);
            let (stands, permits) = overlay.stands();
            shell.bench.stand(stands, permits);
        }
    }
    if let Some(product) = product {
        let overlay = held(shell)?;
        if unreadable.is_none() || overlay.product.is_none() {
            overlay.product = Some(product);
            overlay.keys.renew();
        }
        overlay.prepared = None;
        overlay.unseen = Some(None);
    }
    Ok(inspect(shell, unreadable, &tools))
}

fn inspect(shell: &mut ShellHost, unreadable: Option<String>, tools: &LiveTools) -> Observation {
    let mut view = Observation { unreadable, ..Observation::default() };
    let Some(at) = place(shell) else { return view };
    let (Some(overlay), Some(turns)) = (&mut shell.overlay, &mut shell.turns) else { return view };
    let in_force: Option<Arc<dyn KeysInForce>> = match overlay.is_safe_mode() || view.unreadable.is_some() {
        true => None,
        false => overlay.laid.is_some().then(|| overlay.keys_in_force(tools)).flatten(),
    };
    let overlay = &*overlay;
    let folder = turns.folder().to_owned();
    let Ok(layer) = turns.layer() else { return view };
    let recovery = layer.recovery().map(|error| if error.code == code::COMMIT_FATE { UNKNOWN } else { UNREAD });
    let inputs = overlay.store.as_ref().zip(overlay.laid.as_ref()).zip(overlay.product.as_ref());
    let safe = overlay.is_safe_mode();
    let Some(((store, current), product)) = inputs.filter(|_| !safe && view.unreadable.is_none()) else {
        if recovery.is_some() || layer.settings_step().is_some() || layer.selection_step().is_some() {
            let why = if safe {
                "safe mode does not read your customisations"
            } else {
                "the customisations are not laid in this session"
            };
            view.recorded = Some(Recorded::Unknown(view.unreadable.clone().unwrap_or_else(|| why.into())));
        }
        layer.set_overlay(None, true);
        layer.set_keys(None);
        return view;
    };
    let file = store.overlay();
    let now = one_each(file, current);
    let known = layer.arrangements();
    if let Some(why) = recovery {
        view.recorded = Some(Recorded::Unknown(why.into()));
    } else {
        if let Some(step) = layer.settings_step() {
            let stands = content_for(&now, step, &known);
            view.recorded = Some(if step.to() == stands {
                let left = without_effect(current, file, step);
                if left.is_empty() {
                    Recorded::InUse
                } else {
                    let left = left.into_iter().map(|(e, why)| (e.field, why)).collect();
                    Recorded::Incomplete(Box::new(step.clone()), left)
                }
            } else if step.from() == stands {
                let step = step.clone();
                let product = overlay.with(product, tools, file);
                let why = c600_overlay::step(&product, file, &step, &known)
                    .err()
                    .unwrap_or_else(|| "the file holds the starting settings of this step".into());
                Recorded::Pending(Box::new(step), why)
            } else {
                Recorded::Other
            });
        }
        if let Some(step) = layer.owed_selection(|step| content_for(&now, step, &known)) {
            let id = step.parts()[LAYOUT_IN_USE].as_str().unwrap().to_owned();
            view.recorded.get_or_insert(Recorded::InUse);
            if !current.layouts.iter().any(|l| l.id == id) && matches!(view.recorded, Some(Recorded::InUse)) {
                let missing = vec![(LAYOUT_IN_USE.into(), format!("there is no layout {id}"))];
                view.recorded = Some(Recorded::Incomplete(Box::new(step.clone()), missing));
            }
            let receipt = Selection::new(&folder, step.order, &step.digest()).and_then(|r| Ok((r.confirmed()?, r)));
            if !matches!(receipt, Ok((true, _))) {
                view.owed = Some(Owed { at, order: step.order, id, receipt: receipt.map(|(_, r)| r) });
            }
        }
    }
    let protect = matches!(view.recorded, Some(Recorded::Pending(..) | Recorded::Unknown(_)));
    layer.set_settings(settings(&now), protect);
    layer.set_keys(in_force);
    view
}

fn preview_base(shell: &mut ShellHost) -> Result<Observation, CommitFault> {
    let view = settle(shell)?;
    if let Some(fault) = view.fault {
        return Err(fault);
    }
    if let Some(why) = &view.unreadable {
        return Err(CommitFault::new("not-written", "no", refuse(why)));
    }
    Ok(view)
}

/// What the state tells of the change `one`, which waits: what the preview of a retry shows, also for a change that
/// cannot be applied again now.
fn waiting(shell: &mut ShellHost, one: &OverlayStep) -> Value {
    let tools = live_tools(shell);
    let lists = shell.overlay.as_ref().and_then(|overlay| {
        let file = overlay.store().ok()?.overlay();
        let now = one_each(file, &overlay.over(file, &tools).ok()?);
        let next = with_parts(&now, &sets(&now, one)).ok()?;
        overlay.lists(&next, &overlay.over(&next, &tools).ok()?).ok()
    });
    let [changes, stored] = lists.unwrap_or([("changes", Value::Null), ("stored", Value::Null)]);
    let step = match one.back {
        true => "undo",
        false if one.order == one.action => "change",
        false => "redo",
    };
    let (name, source) = match &one.change.origin {
        Origin::Run(run) => (text(&run.entry), text(&run.module)),
        // A set of keys has a name and no module.
        Origin::Keys { name, .. } => (text(name), Value::Null),
    };
    let way = if one.back { Direction::Redo } else { Direction::Undo };
    let turns = layer(shell).and_then(|layer| layer.layout_hint(way)).is_some_and(|hint| hint.target == one.action);
    let step = ("step", text(step));
    let waiting =
        json::object([("name", name), ("source", source), step, ("turns", Value::Bool(turns)), changes, stored]);
    showing(waiting, one.parts().get(LAYOUT_IN_USE))
}

/// Only a live undo or redo carries the solver's press here. Replayed
/// journal steps are observations and can never enter this path.
fn settle(shell: &mut ShellHost) -> Result<Observation, Failure> {
    let mut view = refresh(shell, None)?;
    let Some(one) = layer(shell).filter(|l| l.recovery().is_none()).and_then(CommandLayer::take_overlay_step) else {
        return Ok(view);
    };
    if let Some(why) = &view.unreadable {
        view.fault = Some(CommitFault::new("not-written", "unknown", refuse(why)));
    } else if !one.change.layout_only() && matches!(view.recorded, Some(Recorded::Other)) {
        view.fault = Some(CommitFault::new("stale", "other", refuse("your customisations changed since this step")));
    } else {
        let prepared = following(shell, &one);
        let fault = publish(shell, &one, prepared, &mut |_| Ok(())).err();
        view = refresh(shell, None)?;
        view.fault = fault;
    }
    Ok(view)
}

fn following(shell: &mut ShellHost, one: &OverlayStep) -> Result<Prepared, Failure> {
    let tools = live_tools(shell);
    let known = layer(shell).map(|layer| layer.arrangements()).unwrap_or_default();
    let overlay = held(shell)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let store = overlay.store()?;
    let over = overlay.with(product, &tools, store.overlay());
    let (next, _) = step(&over, store.overlay(), one, &known).map_err(refuse)?;
    let prepared = if &next == store.overlay() { store.unchanged() } else { store.prepare(next) };
    prepared.map_err(refuse)
}

fn publish(
    shell: &mut ShellHost,
    one: &OverlayStep,
    prepared: Result<Prepared, Failure>,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), CommitFault> {
    if one.change.layout_only() {
        held(shell)?.unseen = Some(place(shell));
        return Ok(());
    }
    let result =
        prepared.map_err(|e| CommitFault::new("not-written", "no", e)).and_then(|p| write(shell, p, true, hook));
    let Err(mut fault) = result else { return Ok(()) };
    let view = refresh(shell, None)?;
    fault.recorded = if fault.published { "yes" } else { view.recorded.as_ref().map_or("unknown", |v| v.told().0) };
    if fault.code == "not-written" {
        fault.failure = refuse(format!("the step is in this session's history: {}", reason(&fault.failure)));
    }
    Err(fault)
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
    let result = carry_out(shell, id, hook);
    let mut view = refresh(shell, None)?;
    let Err(fault) = result else { return hand_over(shell, view) };
    let in_force = if fault.published { held(shell)?.take(&mut view)? } else { None };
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
    let view = preview_base(shell)?;
    let (current_tools, current_place) = (live_tools(shell), place(shell));
    let shown = shown.ok_or_else(|| CommitFault::new("stale", "no", refuse("this is not the last preview")))?;
    let retry = matches!(shown.way, Way::Retry(_));
    let stands = match (&shown.way, &view.recorded) {
        (Way::Retry(one), Some(v)) if v.again() == Some(one) => v.told().0,
        _ => "no",
    };
    let stale = |why: &str| CommitFault::new("stale", stands, refuse(why));
    if current_place != shown.place {
        return Err(stale("the open session changed after this preview was made; prepare it again"));
    }
    if current_tools != shown.tools {
        let replaced = LiveTools { modules: shown.tools.modules.clone(), ..current_tools } == shown.tools;
        return Err(stale(if replaced {
            "a module of this session was replaced after this preview was made; prepare it again"
        } else {
            "registered tool bindings changed after this preview was made"
        }));
    }
    if let Some(Recorded::Unknown(why)) = &view.recorded {
        if !matches!(shown.way, Way::File) && layer(shell).is_some_and(|l| l.recovery().is_some()) {
            return Err(CommitFault::new("unknown", if retry { "unknown" } else { "no" }, refuse(why)));
        }
    }
    match &shown.way {
        Way::Script(staged) if staged.change.layout_only() => {
            let layout = staged.change.after[LAYOUT_IN_USE].as_str().unwrap();
            if !held(shell)?.laid.as_ref().is_some_and(|l| l.layouts.iter().any(|x| x.id == layout)) {
                return Err(stale(&format!("there is no layout {layout}")));
            }
        }
        _ => {
            let overlay = held(shell)?;
            overlay.store()?.check(&shown.prepared).map_err(|e| CommitFault { recorded: stands, ..e.into() })?;
            // Only a copy can be another one than it was: its files lie beside the overlay.
            if overlay.over(shown.prepared.overlay(), &shown.tools)?.digest != shown.digest {
                return Err(stale(
                    "one of your own modules changed on the disk after this preview was made; prepare it again",
                ));
            }
        }
    }
    let one = match &shown.way {
        Way::File => return write(shell, shown.prepared, false, hook),
        Way::Script(staged) => match record(shell, staged) {
            Ok(one) => one,
            Err(fault) => {
                held(shell)?.prepared = (fault.code == NOT_RECORDED).then_some(shown);
                return Err(fault);
            }
        },
        Way::Retry(one) if stands != "no" => OverlayStep::clone(one),
        Way::Retry(_) => return Err(stale("no change waits to be applied again")),
    };
    publish(shell, &one, Ok(shown.prepared), hook)
}

/// Opens the overlay in `folder` (UTF-8, `folder_len` bytes), a folder of the user zone that need not exist, once in the
/// handle's life. A file that cannot be used is set aside in that folder, and the call still succeeds. With `safe_mode`
/// not 0 no customisation is read or written there, and every later write of one is refused. The record of whose text each
/// script is lies in the same folder, also in safe mode, since it changes nothing of the program ([`c600_overlay::record`];
/// [`crate::programs::m6h_program_text`] tells of its damage), and so are the levels that the solver passed
/// ([`crate::lessons`]). Answers as [`m6h_overlay_state`], delivering any damage
/// notice of the overlay once.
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
            let store = Store::open(folder, safe_mode != 0);
            overlay.mended = copies::mended(&store.archive());
            overlay.store = Some(store);
            overlay.tell(None, true);
            shell.bench.account_in(folder);
            shell.marks.keep_in(folder);
            shell.uses.keep_in(folder);
            // Until the lay nobody has read what the solver agreed to.
            let (stands, permits) = held(shell)?.stands();
            shell.bench.stand(stands, permits);
            let view = refresh(shell, None)?;
            shell.answer = held(shell)?.state(&view, Value::Null, None, Value::Null).canonical();
            Ok(())
        })
    }
}

/// What the handle knows now ([`crate::m6h_answer`]): `{"version", "safe_mode", "practice", "file", "line", "overlay",
/// "base", "digest", "kernel", "recorded", "reason", "no_effect", "pending", "applied", "keymap", "fault"}`.
/// `practice` says that a practice copy is open which has customisations of its own: all of this is of them, and so is each
/// change until the copy is left ([`practice`]).
/// `file` is `not-open`, `safe-mode`, `none`, `used`, `set-aside` or `unreadable`. Damage is reported once in
/// `line`. An unreadable file has a null `overlay` and never replaces the applied settings. `base` is the SHA-256 of the
/// file that `overlay` was read from, or null without one: what a change of `overlay` names in [`m6h_overlay_preview`].
/// `digest` is the applied result's, null before
/// [`m6h_overlay_lay`]; `keymap` is the solver's own keys as `{"digest", "revision"}`, which `file.keymap.export` takes,
/// or null without an open session or while they are not in use; `kernel` is `{"state", "part"}` with the state
/// `checking`, `checked`, `unlisted` (a development checkout) or `changed`, and the changed part. The call does not
/// wait for that check, only for the posted keys that are being routed, as every call that reads the session does, and
/// for all of them when it has a step to publish.
///
/// The call also publishes the step that a layout undo or redo made since the last one. `applied` is what the window
/// takes over, as the answer of [`m6h_overlay_commit`]: what this call, or another one that could not say so, put in
/// force since the window was last told; otherwise null. `recorded` tells of the last change of the customisations in the
/// open session's history, and `reason` says why it is as it is, or is null:
///
/// | recorded | what it says |
/// |---|---|
/// | null | there is no change |
/// | `in-use` | the file has the change and the session has its keys |
/// | `incomplete` | the file has it, but the entries in `no_effect` are not in force |
/// | `unconfirmed` | an eligible layout is repeated until the window confirms it |
/// | `pending` | the file has the starting settings |
/// | `other` | the file has different settings |
/// | `unknown` | the file or journal is unavailable, or the journal write is unresolved |
///
/// A simultaneous selection can appear in `applied` even when another step
/// is pending. Only a committed handover carries a confirmation token.
///
/// `pending` tells of the change that waits for as long as it does, and is null otherwise:
/// `{"name", "source", "step", "turns", "changes", "stored"}`. `name` is the entry that asked for the change and `source`
/// its module, or the name of the set of keys that was read in and null; `step` is `change`, or `undo` or `redo` when
/// that step of it waits. `turns` says whether the layout history goes the other way over it next: a change of the
/// arrangement alone stands in no history. The two lists, and `layout` when the step shows one, are the ones that
/// [`m6h_overlay_preview`] answers for a retry; they are there also when the change cannot be applied again now, and
/// null for a change that this program cannot read. Nothing is prepared by it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let view = settle(shell)?;
            tell_state(shell, view)
        })
    }
}

fn tell_state(shell: &mut ShellHost, mut view: Observation) -> Result<(), Failure> {
    let pending = match &view.recorded {
        Some(Recorded::Pending(one, _)) => waiting(shell, one),
        _ => Value::Null,
    };
    let applied = held(shell)?.take(&mut view)?;
    let keymap = layer(shell).and_then(|layer| layer.keymap_reference()).unwrap_or(Value::Null);
    shell.answer = held(shell)?.state(&view, pending, applied, keymap).canonical();
    Ok(())
}

/// Acknowledge a delivered selection with its id and token as
/// `{"layout":"learn","token":"..."}`. A delayed or foreign answer
/// confirms nothing. The receipt belongs to the session alone.
///
/// # Safety
///
/// `handle` is live, `layout` points to `layout_len` readable UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_shown(handle: *mut ShellHost, layout: *const u8, layout_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let layout = utf8(layout, layout_len, "layout")?;
            let parsed = json::parse(layout.as_bytes()).ok();
            let fields = parsed.as_ref().and_then(Value::as_object).filter(|v| v.len() == 2);
            let word = |key: &str| fields?.get(key)?.as_str();
            let (Some(id), Some(token)) = (word("layout"), word("token")) else {
                return Err(refuse("confirm the layout with both its layout id and the token delivered with it"));
            };
            let mut view = settle(shell)?;
            if let Some(owed) = view.owed.as_ref().filter(|x| x.id == id) {
                let delivery = &mut held(shell)?.delivery;
                if delivery.as_ref().is_some_and(|d| d.at == owed.at && d.order == owed.order && token == d.token) {
                    let failed = |e: &io::Error| refuse(format!("cannot confirm this layout: {}", e.kind()));
                    owed.receipt.as_ref().map_err(failed)?.confirm().map_err(|e| failed(&e))?;
                    *delivery = None;
                    view.owed = None;
                }
            }
            tell_state(shell, view)
        })
    }
}

/// Lays the overlay over `product` (UTF-8, `product_len` bytes: the product's description, `magic600-overlay-product`)
/// and gives an open session its keys. Without an open overlay, or in safe mode, the result is the product. Answers
/// `{"version", "digest", "layouts", "keymap", "look", "dropped"}` ([`crate::m6h_answer`]): `layouts` is a whole
/// `magic600-design-workspaces` document, `keymap` a `magic600-design-keymap` override of the shipped keys, `look` the
/// theme values by name, and `dropped` each entry left out as `{"place", "code", "message"}`. A layout to show
/// has both `layout` and `token`. An unreadable file keeps the previous lay or starts with the product defaults.
/// A step of a layout undo or redo that waits is left to the next [`m6h_overlay_state`], which also tells its fault.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `product` points to `product_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_lay(handle: *mut ShellHost, product: *const u8, product_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let product = utf8(product, product_len, "product description")?;
            let mut product = Product::parse(product.as_bytes())
                .map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the product description: {fault}")))?;
            product.router = [Puzzle::JumbleOff, Puzzle::JumbleOn].map(turns::specs).to_vec();
            let view = refresh(shell, Some(product))?;
            hand_over(shell, view)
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
/// A window that changed the file that it had read says which one that was: `{"base": <the "base" of that state>, "to": <the
/// whole overlay file>}`. It is refused when another window has written since, so that nothing of theirs is lost.
///
/// Three other requests take the place of the overlay file (K2's packages C2 and P11):
///
/// - `{"run": <the number of a completed run>, "layout": <the id of the layout in use>}` plans what that run staged
///   ([`completed`]) as one change of the open session, or refuses it all. A run of another session or of another opening
///   of this one, or of a version of its module that the session does not use any more, is refused. The preview is the way
///   in; [`m6h_overlay_commit`] is the solver's Apply. A request that says itself what a run asked for, in a field
///   `customisation`, is refused.
/// - `{"retry": true}` prepares the recorded change that [`m6h_overlay_state`] calls `pending` or `incomplete`, or refuses it with the reason why it still cannot be put in force.
/// - `{"keys": {"file": <the file>, "sha256": <the digest>}}`, both as the answer of `file.keymap.check` has them,
///   prepares what reads that set of keys in: the solver's own keys as a whole, without what the check refused. It is
///   refused when the file was not checked, or when the keys changed since ([`keys`]).
///
/// Three more change the overlay file in force in one thing, the copy that stands in for a shipped module (package C3b):
///
/// - `{"tool": {"replaces": <the shipped module>, "module": <the copy>, "digest": <its digest>}}` puts that copy, as
///   [`m6h_overlay_copies`] lists it, in the place of the shipped module, or refuses it with the reason. A whole overlay file
///   that brings in a copy is held to the same.
/// - `{"shipped": <the shipped module>}` and `{"shipped": null}` give one place, or every one, back to the shipped module.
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
            let view = preview_base(shell)?;
            let bytes = utf8(overlay, overlay_len, "overlay")?.as_bytes();
            let mut left = None;
            let (prepared, way) = match json::parse(bytes).ok().as_ref().and_then(Value::as_object) {
                Some(request) if request.contains_key("customisation") => return Err(refuse(NO_RUN)),
                Some(request) if request.contains_key("run") => script(shell, request)?,
                Some(request) if request.contains_key("retry") => retry(shell, request, view.recorded)?,
                Some(request) if request.contains_key("keys") => keys::read_in(shell, request)?,
                request => {
                    let file = match request.filter(|request| request.contains_key("base")) {
                        Some(request) => Ok(since(shell, request)?),
                        None => {
                            let asked = request.map_or(Ok(None), |request| copies::asked(shell, request))?;
                            asked.map_or_else(|| File::parse(bytes), Ok)
                        }
                    };
                    let file = file.map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {fault}")))?;
                    copies::entering(shell, &file)?;
                    let (one, twice) = single(shell, &file)?;
                    left = twice;
                    (held(shell)?.store()?.prepare(one).map_err(refuse)?, Way::File)
                }
            };
            show(shell, prepared, way, left, out_id)
        })
    }
}

/// Prepares the way back to the overlay before the last write, as [`m6h_overlay_preview`] prepares a write. A copy that the
/// earlier overlay had in the place of a shipped module and that cannot be read any more is left out, and `dropped` says so
/// first, with the code `not-there`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_id` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_undo(handle: *mut ShellHost, out_id: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            preview_base(shell)?;
            let prepared = held(shell)?.store()?.undo().map_err(refuse)?;
            let (one, mut left) = single(shell, prepared.overlay())?;
            if !prepared.without().is_empty() {
                let tools = live_tools(shell);
                let rest = left.map_or_else(|| held(shell)?.over(&one, &tools).map(|laid| laid.dropped), Ok)?;
                left = Some([prepared.without(), &rest].concat());
            }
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

/// The overlay file that a window made of the one which it had read, unless that is not the file any more.
fn since(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<File, Failure> {
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {message}"));
    let (base, to) = match (request.get("base"), request.get("to")) {
        (Some(Value::Null), Some(to)) if request.len() == 2 => (None, to),
        (Some(Value::String(base)), Some(to)) if request.len() == 2 => (Some(base.as_str()), to),
        _ => return Err(malformed("expected the digest of the file that was changed, and the file to write")),
    };
    if held(shell)?.store()?.digest() != base {
        return Err(refuse("another window changed your customisations meanwhile; nothing was written: try again"));
    }
    File::parse(to.canonical().as_bytes()).map_err(|fault| malformed(&fault.to_string()))
}

/// Plans what the run that `request` names staged as one change, and stages it in the open session. The operations and
/// their origin are the host's own record of the run ([`completed`]).
fn script(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let number = request.get("run").and_then(Value::as_i64).and_then(|number| u64::try_from(number).ok());
    let number = number.filter(|_| request.len() == 2).ok_or_else(|| malformed("expected the number of a run"))?;
    let layout = request.get(LAYOUT_IN_USE).and_then(Value::as_str);
    let layout = layout.ok_or_else(|| malformed("the layout in use is missing"))?;

    let (tools, at) = (live_tools(shell), place(shell).ok_or_else(|| refuse("no session is open"))?);
    let overlay = held(shell)?;
    let runs = overlay.runs.as_ref().filter(|(of, _)| *of == at);
    let done = runs.and_then(|(_, runs)| runs.get(&number));
    let done = done.ok_or_else(|| refuse("this run is not one of the open session; run it again"))?;
    in_use(&tools, &done.run, &done.version)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let store = overlay.store()?;
    let product = overlay.with(product, &tools, store.overlay());
    let plan = plan(&product, store.overlay(), layout, &done.operations, &done.run);
    let (plan, operations) = (plan.map_err(refuse)?, done.operations.clone());
    let prepared = if plan.change.layout_only() { store.unchanged() } else { store.prepare(plan.overlay) };
    let prepared = prepared.map_err(refuse)?;
    let layer = layer(shell).ok_or_else(|| refuse("no session is open"))?;
    let staged = layer.stage_customisation(&operations, plan.change).map_err(|error| refuse(error.detail))?;
    Ok((prepared, Way::Script(Box::new(staged))))
}

/// Prepares the recorded change that is not in force yet, or not as a whole.
fn retry(
    shell: &mut ShellHost,
    request: &BTreeMap<String, Value>,
    state: Option<Recorded>,
) -> Result<(Prepared, Way), Failure> {
    if request.len() != 1 || request.get("retry") != Some(&Value::Bool(true)) {
        return Err((M6H_E_INVALID_ARGUMENT, "expected {\"retry\": true}".to_owned()));
    }
    let one = match state {
        Some(Recorded::Pending(one, _) | Recorded::Incomplete(one, _)) => one,
        Some(Recorded::Unknown(why)) => return Err(refuse(why)),
        _ => return Err(refuse("no change waits to be applied again")),
    };
    Ok((following(shell, &one)?, Way::Retry(one)))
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
/// `layout` and `token` when a layout is due. The preview, session and tools must still match. A settings write
/// also checks the file base. A layout choice alone checks the layout before recording and never writes the file.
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
/// | `unknown` | the session cannot record a step until its journal is available |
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

/// Answers `request` (UTF-8 JSON, `request_len` bytes) about the solver's own copies of shipped modules and the library of what
/// they wrote and saved as modules ([`crate::m6h_answer`]).
/// A copy is named by `module` and `digest`, as the list has them. No request puts one in use: [`m6h_overlay_preview`] does.
///
/// Two requests are answered at once, from memory:
///
/// - `{"do": "stands"}` has what is in use in the place of a shipped module, for `m6e_set_modules`: `{"version", "stands":
///   [{"replaces", "digest", "line": [{"record", "text"}], "reason"}]}`, with a `reason` and no line for a copy that cannot be
///   used. It is the same until the overlay in force or the library changes. Each version of the library stands under the name
///   that an import has for it, such as `cycles@3`. With `text`, a script, only the versions that this one uses have their
///   texts, and those that cannot be used are left out unless it names them or their module has no other; `take` has the edits
///   of it that take newer ones, as in the list but without a `reason`. A window asks so at every change of a text, since the
///   texts of a whole library are too long for a frame.
/// - `{"do": "take"}` has the oldest finished answer to one of the others, once: `{"version", "number", "answer", "refused",
///   "waits"}`. `refused` is the sentence for the solver where there is no `answer`. Without a finished one `number` is null,
///   and `waits` says whether another call may have one.
///
/// Every other one is done beside the frame, one at a time and in their order. The call gives `{"version", "number"}`, and
/// `take` the answer with that number, which no other request of this handle has. A newer list takes the place of one that
/// waits, whose number is answered never. What is asked for is refused when another window of the program keeps the folder
/// for 5 s. The end of the handle drops what is not done.
///
/// | request | answer |
/// |---|---|
/// | `{"do": "list"}` | `{"version", "safe_mode", "modules", "entries", "copies", "library", "consents", "take", "told"}` |
/// | `{"do": "copy", "module"}` or with `digest` | a new copy of a shipped module or of a copy: `{"version", "module", "digest", "replaces", "line", "text", "told"}` |
/// | `{"do": "text", "module", "digest"}` | the same of a copy that is there, or of a version of the library, whose `module` is `cycles@3` and whose answer has the module's name |
/// | `{"do": "check", "module", "digest"}` or with `text` | whether it, or the changed `text`, may take the place: `{"version", "module", "replaces", "fits", "reason", "exports"}` |
/// | `{"do": "keep", "module", "digest", "text"}` | keeps the changed text beside the one before, with a digest of its own; answers as `text` |
/// | `{"do": "save", "text"}` | saves the text of a script as the next version of the module that it names: `{"version", "module", "number", "digest", "origin", "told"}` |
/// | `{"do": "remove", "name"}` | removes a file that was set aside, or a version by its digest that no other one and no open script uses, and answers the list |
/// | `{"do": "restore", "name", "version", "digest"}` | brings a removed version back with its number and its text, and answers the list |
/// | `{"do": "package", "text"}` | what the file of a package of another author has and asks for: `{"version", "id", "title", "author", "file", "module", "digest", "digest_matches", "capabilities", "entries": [{"name", "kind", "asks", "reads_state", "in_a_solve"}], "in_a_solve", "sheet", "consent"}` |
/// | `{"do": "script", "digest"}` | the same of an open script of another author, with what it asks for as its `capabilities`: `{"version", "module", "digest", "capabilities", "entries", "in_a_solve", "sheet", "consent"}`; a stage for the own view has one entry, of the kind `stage`, and asks for nothing |
/// | `{"do": "agree", "digest", "sheet"}` | writes the solver's consent for what the `sheet` had down; the module of a package is saved first, unless the library has it: `{"version", "module", "number", "digest", "agreed", "told"}`, where `module`, `number` and `digest` name the version in the library and are null without one |
/// | `{"do": "withdraw", "digest"}` | takes the consent back: `{"version", "digest", "told"}` |
///
/// - `modules` are the names of the shipped modules that may be copied. `entries` is what the overlay names, each as
///   `{"replaces", "module", "digest", "in_use", "reason"}`: with a reason the shipped module works in its place.
/// - `copies` is the archive, each as `{"name", "state", "module", "replaces", "line", "outdated", "in_use", "reason"}`.
///   `state` is `whole`, `damaged` or `set-aside`, and `name` its digest, or the file's name for one that was set aside. `line`
///   is what it was copied from, its parent first and the shipped module last. `outdated` says that the shipped module has
///   another text by now. `reason` says why it cannot be used, and is null for one that can.
/// - `library` is each module that was saved, as `{"name", "versions": [{"version", "digest", "removed", "saved", "origin",
///   "reason", "consent"}], "used_by": [{"name", "version", "on", "newest"}]}`. `saved` is in seconds since 1970. `origin` is
///   the class of the version with all that it uses, `own` or `imported`, and null where one of these does not read. `reason`
///   says why it cannot be used. `used_by` has each version of another module that imports the version `on` of this one. A version with `removed` true was removed: it
///   cannot be used and has no `origin`, its number is never given again, and `reason` says why it cannot be brought back, and
///   is null for one that can.
/// - `consent` is null for a module that the solver wrote. For one of another author it is `{"digest", "script", "id",
///   "title", "author", "capabilities", "entries", "in_a_solve", "sheet", "agreed", "withdrawn", "reason"}`: the digest
///   of the text, which `agree` and `withdraw` take, whether the consent is for an opened script and not for a package,
///   what the package said of itself, the words that the consent has, or that the text asks for where there is none,
///   the entries as `package` has them while there is no consent and null after that, what `agree` takes for these, the
///   two times in seconds since 1970, and why nothing of it may run now, or null. `consents` has the same for each
///   consent that is there, with the `versions` that it is for, such as `rings@1`.
/// - `reads_state` says whether an entry reads the state of the solve, and `in_a_solve` what a solve withholds of it in spite of
///   a consent, as one sentence for the sheet, or null where that is nothing: who reads the state shows nothing, drawings
///   included, and no preview is prepared. Beside `entries` it says so of the whole text: one entry that the check refuses
///   keeps all of them from running as a script, and a script of the solver's own can use the others.
/// - The digest in `script`, `agree` and `withdraw` is the SHA-256 of the text, that of a script with plain line ends, with
///   `sha256:` before it or without. A withdrawal stops the text with the call itself, a run of it with the next frame.
///   `agreed` is false where the module was saved and the consent was not; `told` says why.
/// - `sheet` stands for what the solver is shown: the text, the words and what the package says of itself. `agree` takes the one
///   that was shown, and refuses where the program has no other one for that text by now. It looks at the package that was
///   read last, the consent that is there, the library and the open scripts.
/// - A script of another author, opened from a file, is activated and runs only by a consent. What the solver types into it
///   goes on by that one while it asks for no more, and asks anew otherwise. The consent ends when the file has another text
///   than the program knows of; `reason` says so. That for a package is for its bytes alone.
/// - `take` has, for the newest version of each module and each module of which it imports an earlier version than the newest,
///   `{"name", "module", "from", "to", "edit": {"start", "end", "text"}, "reason"}`: the edit of its text that takes the
///   newest, with places in Unicode scalars. `reason` says why the text would be refused after that edit alone.
/// - `text` is for a script of the session that is shown as `opened` ([`crate::programs::m6h_program_text`]): the host knows
///   it as a copy, in this session only: once another one is open, the answers of `copy` and `text` are refused. A changed
///   text is kept once its script was saved, as the text that the host then knows as this copy's.
/// - `exports` is each export as `{"name", "became"}`, which is `same`, `other` or `added`.
/// - `told` are sentences that the solver must see: what a write did to a damaged file, or why nothing is listed.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `request` points to `request_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_copies(handle: *mut ShellHost, request: *const u8, request_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.answer = copies::ask(shell, utf8(request, request_len, "request")?)?.canonical();
            Ok(())
        })
    }
}
