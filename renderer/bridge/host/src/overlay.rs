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
//! A script's changes (K2's package C2; draft) take the same way. [`m6h_overlay_preview`] plans what a run staged as one
//! change of the open session, and [`m6h_overlay_commit`] is the solver's Apply:
//!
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
    changes, content, lay, plan, step, stored_changes, with_parts, Binding, CommitError, Dropped, Found, Laid, Layout,
    Overlay as File, Prepared, Product, Store, WriteStep, LAYOUT_IN_USE,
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
    /// The language modules that the session uses, each with the digest of its checked version, once the host was told
    /// of it ([`activated`]).
    modules: BTreeMap<String, Option<String>>,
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
    /// The settings have it.
    Published,
    /// The settings are still the ones before it. With the reason, once this run failed to put it in force.
    Pending(Box<OverlayStep>, Option<String>),
    /// A later change took its place.
    Other,
    /// The journal cannot say which change is the last one. With `fate`, the fate of a write of this run is not known,
    /// and nothing of the overlay is prepared or published until it is.
    Unknown { fate: bool },
}

impl Recorded {
    /// The word of [`m6h_overlay_state`], and its reason.
    fn told(&self) -> (&'static str, Option<&str>) {
        match self {
            Recorded::Published => ("published", None),
            Recorded::Pending(_, reason) => ("pending", reason.as_deref()),
            Recorded::Other => ("other", None),
            Recorded::Unknown { fate } => ("unknown", Some(if *fate { UNKNOWN } else { UNREAD })),
        }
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
    /// The session and its last change that this run has published, or has seen replaced by a later one.
    settled: Option<(Arc<()>, OverlayStep)>,
    /// The session, its last change that this run could not put in force, and the reason.
    behind: Option<(Arc<()>, OverlayStep, String)>,
    /// The session, and the digest of the checked version of each module that it uses ([`activated`]).
    modules: Option<(Arc<()>, BTreeMap<String, String>)>,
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

/// Tells the overlay which checked version of the language module `module` the open session uses from now on, by its
/// closure's digest. A preview that was made with another version of any module is refused at its commit, and so is the
/// run of another version of `module` at its preview.
///
/// Nothing in the host activates a module yet, so no export reaches this: the runs' package (K2's P6) calls it where it
/// activates one. Until then a registered module has no digest here. It cannot fail, since the module is active by then;
/// without an open session there is nothing to tell.
pub fn activated(shell: &mut ShellHost, module: &str, digest: &str) {
    // A session that is lost on the way has no module either.
    let _ = shell.drain_keys();
    let Some(Place { instance, .. }) = place(shell) else { return };
    let Some(overlay) = shell.overlay.as_mut() else { return };
    let mut modules = overlay.modules.take().filter(|(at, _)| Arc::ptr_eq(at, &instance)).unwrap_or_default().1;
    modules.insert(module.to_owned(), digest.to_owned());
    overlay.modules = Some((instance, modules));
}

/// What the open session's language modules have registered.
fn live_tools(shell: &mut ShellHost) -> LiveTools {
    let told = shell.overlay.as_ref().and_then(|overlay| overlay.modules.clone());
    let instance = place(shell).map(|place| place.instance);
    let digests = told.filter(|(at, _)| instance.is_some_and(|instance| Arc::ptr_eq(at, &instance)));
    let mut modules: BTreeMap<String, Option<String>> =
        digests.into_iter().flat_map(|(_, digests)| digests).map(|(module, digest)| (module, Some(digest))).collect();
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

    /// The digest of the settings in force, or none while they are not in use: before they are opened and laid, and in
    /// safe mode.
    fn content(&self) -> Option<String> {
        let store = self.store.as_ref().filter(|store| *store.found() != Found::SafeMode)?;
        self.laid.as_ref().map(|_| content(store.overlay()))
    }

    /// Keeps `prepared` as the one preview (pinned to `tools` and `place`) and answers what it changes against the state
    /// that was really applied (`self.laid`), never recomputing the baseline from today's tools.
    fn preview(
        &mut self,
        prepared: Prepared,
        tools: LiveTools,
        place: Option<Place>,
        way: Way,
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
            ("dropped", dropped(&then.dropped)),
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

    /// `recorded` is [`recorded`]'s, `pending` what [`waiting`] tells of it, and `fault` why [`settle`] could not publish
    /// a step just now. The window takes over what it was not told of yet.
    fn state(&mut self, recorded: Option<&Recorded>, pending: Value, fault: Option<&Failure>) -> Value {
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
            ("reason", or_null(waits)),
            ("pending", pending),
            ("fault", or_null(fault.map(reason))),
            ("applied", self.unseen.take().unwrap_or(Value::Null)),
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

/// Puts `laid` in force and writes `prepared`, if there is anything to write, and keeps the answer for the window with
/// `layout`, the one to show, if any. When the write fails before it is published, the keys and the look go back.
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
    if let Some(answer) = held(shell)?.unseen.take() {
        shell.answer = answer.canonical();
    }
    Ok(())
}

/// Where the open session's last change of the customisations stands; none for a session without one, and while the
/// customisations are not in use.
fn recorded(shell: &mut ShellHost) -> Option<Recorded> {
    let overlay = shell.overlay.as_ref()?;
    let (now, settled, behind) = (overlay.content()?, overlay.settled.clone(), overlay.behind.clone());
    let layer = layer(shell)?;
    let step = layer.overlay_step().cloned();
    if let Some(error) = layer.recovery() {
        let fate = error.code == code::COMMIT_FATE;
        return (fate || step.is_some()).then_some(Recorded::Unknown { fate });
    }
    let step = step?;
    let is_last = |at: &Arc<()>, one: &OverlayStep| Arc::ptr_eq(at, layer.instance()) && *one == step;
    let failed = behind.filter(|(at, one, _)| is_last(at, one)).map(|(_, _, reason)| reason);
    let settled = settled.is_some_and(|(at, one)| is_last(&at, &one));
    Some(if failed.is_none() && step.to() == now {
        Recorded::Published
    } else if failed.is_some() || (step.from() == now && !settled) {
        Recorded::Pending(Box::new(step), failed)
    } else {
        Recorded::Other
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

/// The recorded change that waits to be put in force.
fn pending(shell: &mut ShellHost) -> Result<Box<OverlayStep>, CommitFault> {
    match recorded(shell) {
        Some(Recorded::Pending(step, _)) => Ok(step),
        Some(Recorded::Unknown { fate }) => {
            Err(CommitFault::new("unknown", "unknown", refuse(if fate { UNKNOWN } else { UNREAD })))
        }
        _ => Err(CommitFault::new("stale", "no", refuse("no change waits to be applied again"))),
    }
}

/// What the state tells of the change `one`, which waits: what the preview of a retry shows, also for a change that
/// cannot be applied again now.
fn waiting(shell: &mut ShellHost, one: &OverlayStep) -> Value {
    let tools = live_tools(shell);
    let lists = shell.overlay.as_ref().and_then(|overlay| {
        let next = with_parts(overlay.store.as_ref()?.overlay(), one.parts()).ok()?;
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
    let now = shell.overlay.as_ref().and_then(Overlay::content);
    let behind = matches!(recorded(shell), Some(Recorded::Pending(..)));
    if let Some(layer) = layer(shell) {
        layer.set_overlay(now, behind);
    }
}

/// Marks the session's last change as dealt with, and tells the session which settings are in force.
fn settled(shell: &mut ShellHost) {
    let last = layer(shell).and_then(|layer| Some((Arc::clone(layer.instance()), layer.overlay_step()?.clone())));
    if let Some(overlay) = shell.overlay.as_mut() {
        (overlay.settled, overlay.behind) = (last, None);
    }
    tell(shell);
}

/// Keeps why `step`, the session's last change, is not in force, and tells the session that it is behind.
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
    let ready = following(shell, one).and_then(|(next, laid)| {
        let store = held(shell)?.store()?;
        let prepared = match reviewed {
            _ if one.to() == content(store.overlay()) => None,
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
        settled(shell);
        return written.map_err(|fault| CommitFault { recorded: "yes", ..fault });
    }
    written.map_err(|CommitFault { failure, .. }| {
        let reason = reason(&failure);
        failed(shell, one, reason);
        let detail = format!("the change is in this session's history, but not in your customisations yet: {reason}");
        CommitFault::new("not-written", "pending", refuse(detail))
    })
}

/// Tells the open session which settings are in force, and publishes the step that a layout undo or redo made since the
/// last call, keeping the answer for the window ([`publish`]). In safe mode, and before the overlay is laid, the session
/// is told of none, and nothing is published; neither is it while the journal's fate is not known.
fn settle(shell: &mut ShellHost) -> Result<(), CommitFault> {
    tell(shell);
    if !layer(shell).is_some_and(|layer| layer.overlay_waits()) {
        return Ok(());
    }
    // The posted keys come first, so that none comes between the step and its settings.
    shell.drain_keys()?;
    let used = shell.overlay.as_ref().and_then(Overlay::content).is_some();
    let settled = layer(shell).filter(|layer| layer.recovery().is_none());
    match settled.and_then(CommandLayer::take_overlay_step).filter(|_| used) {
        Some(one) => publish(shell, &one, None, &mut |_| Ok(())),
        None => Ok(()),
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
    let in_force = if fault.published { held(shell)?.unseen.take() } else { None };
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
        (Some(Way::Retry(one)), Some(Recorded::Pending(step, _))) if *one == step => "pending",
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
                settled(shell);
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
/// "kernel", "recorded", "reason", "pending", "applied", "fault"}`.
/// `file` is `not-open`, `safe-mode`, `none`, `used` or `set-aside`; `line` is the sentence to say once, or null after it
/// has been delivered; `overlay` is the overlay in force as its file has it; `digest` is the laid result's, null before
/// [`m6h_overlay_lay`]; `kernel` is `{"state", "part"}` with the state `checking`, `checked`, `unlisted` (a development
/// checkout) or `changed`, and the changed part. The call does not wait for that check, only for the posted keys that are
/// being routed, as every call that reads the session does, and for all of them when it has a step to publish.
///
/// The call also publishes the step that a layout undo or redo made since the last one. `applied` is what the window
/// takes over, as the answer of [`m6h_overlay_commit`]: what this call, or another one that could not say so, put in
/// force since the window was last told; otherwise null. `recorded` tells of the last change of the customisations in the
/// open session's history: null for none, `published`, `pending` when it is not in force, `other` when the file has a
/// later change, and `unknown` when the journal cannot say which change is the last. `reason` says why the change is
/// `pending` or `unknown` for as long as it is, and is null for a pending one that this run did not try yet. `fault` is
/// the sentence for what went wrong when this call published a step: the change is then `pending`, or `published` when
/// only the final folder sync failed.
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
            let fault = settle(shell).err().map(Failure::from);
            let recorded = recorded(shell);
            let pending = match &recorded {
                Some(Recorded::Pending(one, _)) => waiting(shell, one),
                _ => Value::Null,
            };
            shell.answer = held(shell)?.state(recorded.as_ref(), pending, fault.as_ref()).canonical();
            Ok(())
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
/// - `{"customisation": <what a run staged>, "layout": <the id of the layout in use>}` plans a script's changes as one
///   change of the open session, or refuses them all. What a run staged is
///   `{"operations", "module", "entry", "author", "closure", "source", "policy"}`, whole, and its author is the solver.
///   The preview is the way in; [`m6h_overlay_commit`] is the solver's Apply.
/// - `{"retry": true}` prepares the recorded change that [`m6h_overlay_state`] calls `pending`, or refuses it with the
///   reason why it still cannot be put in force.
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
            let (prepared, way) = match json::parse(bytes).ok().as_ref().and_then(Value::as_object) {
                Some(request) if request.contains_key("customisation") => script(shell, request)?,
                Some(request) if request.contains_key("retry") => retry(shell, request)?,
                _ => {
                    let file = File::parse(bytes);
                    let file = file.map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {fault}")))?;
                    nothing_pending(shell)?;
                    (held(shell)?.store()?.prepare(file).map_err(refuse)?, Way::File)
                }
            };
            show(shell, prepared, way, out_id)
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
            show(shell, prepared, Way::File, out_id)
        })
    }
}

/// What a run staged, and the layout in use, as [`m6h_overlay_preview`]'s request names them.
///
/// The one thing that is missing here is the host's own reference to a run that completed. The request carries the run's
/// answer as the window got it, so its form is checked, its module's version where the host knows it ([`activated`]) and
/// everything that it asks for, but not that this run happened, in this session and epoch. When the host runs the
/// programs itself (K2's package P6), the number of a completed job takes the place of the JSON in `customisation`, and
/// this function looks up the run's operations and provenance by it. No caller changes with it.
fn asked<'a>(request: &'a BTreeMap<String, Value>) -> Result<(Vec<Operation>, Run, &'a str), Failure> {
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let answer = request.get("customisation").and_then(Value::as_object);
    let mut run = answer.filter(|_| request.len() == 2).ok_or_else(|| malformed("not what a run answers"))?.clone();
    let layout = request.get(LAYOUT_IN_USE).and_then(Value::as_str);
    let layout = layout.ok_or_else(|| malformed("the layout in use is missing"))?;
    let operations = run.remove("operations").ok_or_else(|| malformed("not what a run answers"))?;
    let operations = Operation::list(&operations).map_err(|message| malformed(&message))?;
    let run = Run::from_json(&Value::Object(run));
    let run = run.ok_or_else(|| malformed("the run of your own program that asks for them is not named whole"))?;
    Ok((operations, run, layout))
}

/// Plans what a run staged as one change, and stages it in the open session.
fn script(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    let (operations, run, layout) = asked(request)?;
    nothing_pending(shell)?;

    let tools = live_tools(shell);
    if tools.modules.get(&run.module).is_some_and(|now| now.as_ref().is_some_and(|now| *now != run.closure)) {
        return Err(refuse(format!("another version of {} is in use since this run; run it again", run.module)));
    }
    let overlay = held(shell)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let store = overlay.store()?;
    let plan = plan(&with_tools(product, &tools), store.overlay(), layout, &operations, &run).map_err(refuse)?;
    let prepared = store.prepare(plan.overlay).map_err(refuse)?;
    let layer = layer(shell).ok_or_else(|| refuse("no session is open"))?;
    let staged = layer.stage_customisation(&operations, plan.change).map_err(|error| refuse(error.detail))?;
    Ok((prepared, Way::Script(Box::new(staged))))
}

/// Prepares the recorded change that is not in force yet.
fn retry(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    if request.len() != 1 || request.get("retry") != Some(&Value::Bool(true)) {
        return Err((M6H_E_INVALID_ARGUMENT, "expected {\"retry\": true}".to_owned()));
    }
    let one = pending(shell)?;
    let (next, _) = following(shell, &one).inspect_err(|failure| failed(shell, &one, reason(failure)))?;
    Ok((held(shell)?.store()?.prepare(next).map_err(refuse)?, Way::Retry(one)))
}

/// Answers the preview of `prepared`, with the layout to show when the change names one.
///
/// # Safety
///
/// `out_id` is null or writable.
unsafe fn show(shell: &mut ShellHost, prepared: Prepared, way: Way, out_id: *mut u64) -> Result<(), Failure> {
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
    let (id, answer) = held(shell)?.preview(prepared, tools, place, way)?;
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
