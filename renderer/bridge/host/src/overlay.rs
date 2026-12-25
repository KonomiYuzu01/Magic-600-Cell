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
//!    once the solver has confirmed it, and answers what [`m6h_overlay_lay`] does.
//!
//! A script's changes (K2's package C2; draft) take the same way. [`m6h_overlay_preview`] plans what a run staged as one
//! change of the open session, and [`m6h_overlay_commit`] is the solver's Apply:
//!
//! - The session's journal comes first ([`c600_command::customisation`]). Only once the change is durable there is the
//!   overlay file replaced, if it is still the one that the change was made over, and the keys and the look put in force
//!   with it. A journal write that failed, or whose fate is not known, publishes nothing.
//! - A layout undo or redo that steps such a change is published by the next call of this module; the window calls
//!   [`m6h_overlay_state`] after one.
//! - When the file cannot be replaced, or the program stopped before it was, the change waits: [`m6h_overlay_state`] says
//!   `pending`, no other overlay is previewed, and the solver either applies it again (a preview of `{"retry": true}`,
//!   which writes no second journal entry) or undoes it in the layout history. Opening a session publishes nothing.
//! - A file that is neither the change's start nor its end belongs to a later change. It is never written over.
//!
//! The answers are JSON ([`crate::m6h_answer`]) with `version` [`OVERLAY_VERSION`]. A fault of the overlay's own is in an
//! answer or in a refusal's message, which name files and never a folder. The exports' C# declarations belong in
//! `HostLibrary.Overlay.cs`.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_command::customisation::{Operation, OverlayStep, Staged};
use c600_command::keys::keymap::bindable;
use c600_command::{Status, Table};
use c600_input::BindingSpec;
use c600_kernel::json::{self, Value};
use c600_kernel::parallel::Background;
use c600_kernel::Kernel;
use c600_overlay::kernel::{check, Changed, Verified};
use c600_overlay::{
    changes, content, lay, plan, with_parts, Binding, Dropped, Found, Laid, Layout, Overlay as File, Prepared, Product,
    Store, WriteStep, LAYOUT_IN_USE,
};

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

/// What the open session's language modules add to the product.
#[derive(Clone, Debug, Default, PartialEq)]
struct LiveTools {
    puzzle: Option<Puzzle>,
    /// The registered tool bindings, identified by origin.
    keys: Vec<BindingSpec>,
    /// The registered rows that only show something and take no argument, with their kinds: a key may go to one.
    rows: BTreeMap<String, String>,
}

/// The one preview that waits for the solver.
struct Shown {
    id: u64,
    prepared: Prepared,
    /// What the session's modules had registered when the preview was made.
    tools: LiveTools,
    way: Way,
}

/// How a confirmed preview is carried out.
enum Way {
    /// The overlay file is written, with no entry in a session.
    File,
    /// A script's change goes through the session's journal first.
    Script(Box<Staged>),
    /// The journal's action of this order holds the change already; only the file is behind.
    Retry(u64),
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
    settled: Option<(String, OverlayStep)>,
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

/// What the open session's language modules have registered.
fn live_tools(shell: &mut ShellHost) -> LiveTools {
    let Some(turns) = shell.turns.as_mut() else { return LiveTools::default() };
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

    /// Keeps `prepared` as the one preview (pinned to `tools`) and answers what it changes against the state that was
    /// really applied (`self.laid`), never recomputing the baseline from today's tools.
    fn preview(&mut self, prepared: Prepared, tools: LiveTools, way: Way) -> Result<(u64, Value), Failure> {
        let _ = self.store()?;
        let now = self.laid.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
        let then = self.over(prepared.overlay(), &tools)?;
        let diff = changes(now, &then);
        self.previews += 1;
        self.prepared = Some(Shown { id: self.previews, prepared, tools, way });
        let changes = diff.into_iter().map(|change| {
            json::object([("place", text(&change.place)), ("before", change.before), ("after", change.after)])
        });
        let answer = json::object([
            ("version", Value::Int(OVERLAY_VERSION)),
            ("id", Value::Int(self.previews as i64)),
            ("digest", text(&then.digest)),
            ("changes", Value::Array(changes.collect())),
            ("dropped", dropped(&then.dropped)),
        ]);
        Ok((self.previews, answer))
    }

    /// `recorded` is [`recorded`]'s, and `applied` what [`settle`] just published.
    fn state(&mut self, recorded: Option<&str>, applied: Result<Option<Value>, Failure>) -> Value {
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
            ("fault", applied.as_ref().err().map_or(Value::Null, |fault| text(reason(fault)))),
            ("applied", applied.ok().flatten().unwrap_or(Value::Null)),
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
        ("look", Value::Object(laid.look.iter().map(|(name, value)| (name.clone(), text(value))).collect())),
        ("dropped", dropped(&laid.dropped)),
    ])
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

/// Puts `laid` in force and writes `prepared`, if there is anything to write. When the write fails before it is
/// published, the keys and the look go back, and the answer's first part is false.
fn write(
    shell: &mut ShellHost,
    prepared: Option<Prepared>,
    laid: Laid,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), (bool, Failure)> {
    // The session's keys first: when the router refuses them, nothing is written.
    rebind(shell, &laid).map_err(|failure| (false, failure))?;
    let overlay = held(shell).map_err(|failure| (false, failure))?;
    let before = overlay.laid.replace(laid);
    let store = overlay.store.as_mut().zip(prepared);
    let Err(error) = store.map_or(Ok(()), |(store, prepared)| store.commit_with_hook(prepared, hook)) else {
        return Ok(());
    };
    // Once the new overlay is published on disk, the live keys and the laid state stay aligned with the disk.
    if !error.published {
        if let Some(before) = before {
            rebind(shell, &before).map_err(|failure| (false, failure))?;
            held(shell).map_err(|failure| (false, failure))?.laid = Some(before);
        }
    }
    Err((error.published, refuse(error.message)))
}

/// Where the session's last change of the customisations stands against the settings in force: `published`, `pending`
/// when it still leads from them to others, and `other` when a later change took its place.
fn recorded(shell: &mut ShellHost) -> Option<(&'static str, OverlayStep)> {
    let overlay = shell.overlay.as_ref()?;
    let (now, settled) = (overlay.content()?, overlay.settled.clone());
    let layer = shell.turns.as_mut()?.layer().ok()?;
    let step = layer.overlay_step()?.clone();
    let place = if step.to() == now {
        "published"
    } else if step.from() == now && settled != Some((layer.revision().session.clone(), step.clone())) {
        "pending"
    } else {
        "other"
    };
    Some((place, step))
}

/// Refuses while a recorded change waits for the overlay file.
fn nothing_pending(shell: &mut ShellHost) -> Result<(), Failure> {
    match recorded(shell) {
        Some(("pending", _)) => Err(refuse(
            "a change in this session's history is not in your customisations yet; apply it again or undo it first",
        )),
        _ => Ok(()),
    }
}

/// Marks the session's last change as dealt with, and tells the layer which settings are in force.
fn settled(shell: &mut ShellHost) {
    let now = shell.overlay.as_ref().and_then(Overlay::content);
    let Some(layer) = shell.turns.as_mut().and_then(|turns| turns.layer().ok()) else { return };
    layer.set_overlay(now);
    let last = layer.overlay_step().cloned().map(|step| (layer.revision().session.clone(), step));
    if let Some(overlay) = shell.overlay.as_mut() {
        overlay.settled = last;
    }
}

/// The settings that `step` leads to from the ones in force.
fn target(shell: &mut ShellHost, step: &OverlayStep) -> Result<File, Failure> {
    let now = held(shell)?.store()?.overlay();
    if step.to() == content(now) {
        return Ok(now.clone());
    }
    let next = with_parts(now, step.parts()).map_err(refuse)?;
    match step.from() == content(now) && step.to() == content(&next) {
        true => Ok(next),
        false => Err(refuse("your customisations changed since this change was made, so it is not applied over them")),
    }
}

/// Publishes a durable `step`: the overlay file, unless it holds the settings already, with the keys and the look. The
/// answer is [`m6h_overlay_lay`]'s, with the layout to show when the step changes it.
fn publish(
    shell: &mut ShellHost,
    step: &OverlayStep,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<Value, Failure> {
    let behind = |failure: &Failure| {
        let reason = reason(failure);
        refuse(format!("the change is in this session's history, but not in your customisations yet: {reason}"))
    };
    let next = target(shell, step).map_err(|failure| behind(&failure))?;
    let tools = live_tools(shell);
    let overlay = held(shell)?;
    let laid = overlay.over(&next, &tools)?;
    let prepared = match step.to() == content(overlay.store()?.overlay()) {
        true => None,
        false => Some(overlay.store()?.prepare(next).map_err(|message| behind(&refuse(message)))?),
    };
    let mut answer = answer(&laid);
    if let (Value::Object(fields), Some(layout)) = (&mut answer, step.parts().get(LAYOUT_IN_USE)) {
        fields.insert(LAYOUT_IN_USE.to_owned(), layout.clone());
    }
    match write(shell, prepared, laid, hook) {
        Ok(()) => settled(shell),
        Err((false, failure)) => return Err(behind(&failure)),
        Err((true, failure)) => {
            settled(shell);
            shell.answer = answer.canonical();
            return Err(failure);
        }
    }
    Ok(answer)
}

/// Tells the open session which settings are in force, and publishes the step that a layout undo or redo made since the
/// last call. In safe mode, and before the overlay is laid, the session is told of none, and nothing is published.
fn settle(shell: &mut ShellHost, hook: &mut dyn FnMut(WriteStep) -> io::Result<()>) -> Result<Option<Value>, Failure> {
    let now = shell.overlay.as_ref().and_then(Overlay::content);
    let Some(layer) = shell.turns.as_mut().and_then(|turns| turns.layer().ok()) else { return Ok(None) };
    let used = now.is_some();
    layer.set_overlay(now);
    match layer.take_overlay_step().filter(|_| used) {
        Some(step) => publish(shell, &step, hook).map(Some),
        None => Ok(None),
    }
}

/// Records a script's change in the session, once the solver has confirmed it. An answer that is not a durable
/// completion publishes nothing; a change that was refused or rolled back stays for another press.
fn record(shell: &mut ShellHost, staged: &Staged) -> Result<OverlayStep, (bool, Failure)> {
    let gone = || (false, refuse("no session is open"));
    let turns = shell.turns.as_mut().ok_or_else(gone)?;
    let layer = turns.layer().map_err(|_| gone())?;
    layer.approve_customisation(&staged.reference).map_err(|error| (false, refuse(error.detail)))?;
    let receipt = turns.invoke(staged.row, staged.args.clone());
    shell.reconcile();
    let not_recorded = |detail: &str| {
        (true, refuse(format!("the change was not recorded, so your customisations stay as they are: {detail}")))
    };
    match receipt.map_err(|error| not_recorded(&error))?.status {
        Status::Completed(_) => {}
        Status::Refused(error) | Status::Failed(error) => return Err(not_recorded(&error.detail)),
        _ => {
            let message = "it is not known whether the change was recorded, so your customisations stay as they are";
            return Err((false, refuse(message)));
        }
    }
    let layer = shell.turns.as_mut().and_then(|turns| turns.layer().ok()).ok_or_else(gone)?;
    layer.take_overlay_step().ok_or_else(|| (false, refuse("the change is not in the session's history")))
}

/// Commits preview `id` with an optional write-step hook for crash and sync-failure testing.
pub fn commit_with_hook(
    shell: &mut ShellHost,
    id: u64,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), Failure> {
    shell.drain_keys()?;
    settle(shell, &mut |_| Ok(()))?;
    let current_tools = live_tools(shell);
    let overlay = held(shell)?;
    let shown = overlay.prepared.take_if(|shown| shown.id == id);
    let shown = shown.ok_or_else(|| refuse("this is not the last preview"))?;
    if current_tools != shown.tools {
        return Err(refuse("registered tool bindings changed after this preview was made"));
    }
    let step = match &shown.way {
        Way::File => {
            nothing_pending(shell)?;
            let laid = held(shell)?.over(shown.prepared.overlay(), &current_tools)?;
            let answer = answer(&laid).canonical();
            let written = write(shell, Some(shown.prepared), laid, hook);
            if matches!(written, Ok(()) | Err((true, _))) {
                settled(shell);
                shell.answer = answer;
            }
            return written.map_err(|(_, failure)| failure);
        }
        Way::Script(staged) => {
            nothing_pending(shell)?;
            held(shell)?.store()?.check(&shown.prepared).map_err(refuse)?;
            match record(shell, staged) {
                Ok(step) => step,
                Err((keep, failure)) => {
                    held(shell)?.prepared = keep.then_some(shown);
                    return Err(failure);
                }
            }
        }
        Way::Retry(order) => match recorded(shell) {
            Some(("pending", step)) if step.order == *order => step,
            _ => return Err(refuse("no change waits to be applied again")),
        },
    };
    shell.answer = publish(shell, &step, hook)?.canonical();
    Ok(())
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
            shell.answer = overlay.state(None, Ok(None)).canonical();
            Ok(())
        })
    }
}

/// What the handle knows now ([`crate::m6h_answer`]):
/// `{"version", "safe_mode", "file", "line", "overlay", "digest", "kernel", "recorded", "applied", "fault"}`. `file` is `not-open`, `safe-mode`, `none`,
/// `used` or `set-aside`; `line` is the sentence to say once, or null after it has been delivered; `overlay` is the
/// overlay in force as its file has it; `digest` is the laid result's, null before [`m6h_overlay_lay`]; `kernel` is
/// `{"state", "part"}` with the state `checking`, `checked`, `unlisted` (a development checkout) or `changed`, and the
/// changed part. The call waits for nothing.
///
/// The call also publishes the step that a layout undo or redo made since the last one: `applied` is then the answer of
/// [`m6h_overlay_commit`], and otherwise null. `recorded` tells of the last change of the customisations in the open
/// session's history: null for none, `published`, `pending` when the overlay file is still the one before it, with the
/// reason in `fault` when this call tried, and `other` when the file has a later change.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let applied = settle(shell, &mut |_| Ok(()));
            let recorded = recorded(shell).map(|(place, _)| place);
            shell.answer = held(shell)?.state(recorded, applied).canonical();
            Ok(())
        })
    }
}

/// Lays the overlay over `product` (UTF-8, `product_len` bytes: the product's description, `magic600-overlay-product`)
/// and gives an open session its keys. Without an open overlay, or in safe mode, the result is the product. Answers
/// `{"version", "digest", "layouts", "keymap", "look", "dropped"}` ([`crate::m6h_answer`]): `layouts` is a whole
/// `magic600-design-workspaces` document, `keymap` a `magic600-design-keymap` override of the shipped keys, `look` the
/// theme values by the stored appearance's names, and `dropped` each entry that is not in force as
/// `{"place", "code", "message"}`.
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
            shell.answer = answer(&laid).canonical();
            let overlay = held(shell)?;
            (overlay.product, overlay.laid, overlay.prepared) = (Some(product), Some(laid), None);
            // A step that cannot be published now stays pending, as the state says.
            if let Ok(Some(applied)) = settle(shell, &mut |_| Ok(())) {
                shell.answer = applied.canonical();
            }
            Ok(())
        })
    }
}

/// Prepares a write of `overlay` (UTF-8, `overlay_len` bytes: a whole overlay file) in the place of any earlier preview,
/// and writes nothing. `*out_id` gets the preview's id. Answers `{"version", "id", "digest", "changes", "dropped"}`
/// ([`crate::m6h_answer`]), each change as `{"place", "before", "after"}` with null for nothing. An overlay that breaks
/// the format answers [`M6H_E_INVALID_ARGUMENT`] with the place of the fault.
///
/// Two other requests take the place of the overlay file (K2's package C2):
///
/// - `{"customisation": <what a run staged>, "layout": <the id of the layout in use>}` plans a script's changes as one
///   change of the open session, or refuses them all. The preview is the way in; [`m6h_overlay_commit`] is the solver's
///   Apply.
/// - `{"retry": true}` prepares the recorded change that [`m6h_overlay_state`] calls `pending`.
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
            settle(shell, &mut |_| Ok(()))?;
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
            settle(shell, &mut |_| Ok(()))?;
            nothing_pending(shell)?;
            let prepared = held(shell)?.store()?.undo().map_err(refuse)?;
            show(shell, prepared, Way::File, out_id)
        })
    }
}

/// Plans what a run staged as one change, and stages it in the open session.
fn script(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    let malformed = |message: &str| (M6H_E_INVALID_ARGUMENT, format!("the script's changes: {message}"));
    let run = request.get("customisation").and_then(Value::as_object);
    let run = run.filter(|_| request.len() == 2).ok_or_else(|| malformed("not what a run answers"))?;
    let layout = request.get(LAYOUT_IN_USE).and_then(Value::as_str);
    let layout = layout.ok_or_else(|| malformed("the layout in use is missing"))?;
    let program = run.get("closure").and_then(Value::as_str);
    let program = program.ok_or_else(|| malformed("the program's digest is missing"))?;
    let operations = run.get("operations").ok_or_else(|| malformed("not what a run answers"))?;
    let operations = Operation::list(operations).map_err(|message| malformed(&message))?;
    nothing_pending(shell)?;

    let tools = live_tools(shell);
    let overlay = held(shell)?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let store = overlay.store()?;
    let plan = plan(&with_tools(product, &tools), store.overlay(), layout, &operations, program).map_err(refuse)?;
    let prepared = store.prepare(plan.overlay).map_err(refuse)?;
    let layer =
        shell.turns.as_mut().and_then(|turns| turns.layer().ok()).ok_or_else(|| refuse("no session is open"))?;
    let staged = layer.stage_customisation(&operations, plan.change).map_err(|error| refuse(error.detail))?;
    Ok((prepared, Way::Script(Box::new(staged))))
}

/// Prepares the recorded change that the overlay file does not have yet.
fn retry(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    if request.len() != 1 || request.get("retry") != Some(&Value::Bool(true)) {
        return Err((M6H_E_INVALID_ARGUMENT, "expected {\"retry\": true}".to_owned()));
    }
    let Some(("pending", step)) = recorded(shell) else {
        return Err(refuse("no change waits to be applied again"));
    };
    let next = target(shell, &step)?;
    Ok((held(shell)?.store()?.prepare(next).map_err(refuse)?, Way::Retry(step.order)))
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
        Way::Retry(_) => recorded(shell).and_then(|(_, step)| step.parts().get(LAYOUT_IN_USE).cloned()),
    };
    if !matches!(way, Way::Script(_)) {
        if let Some(layer) = shell.turns.as_mut().and_then(|turns| turns.layer().ok()) {
            layer.drop_customisation();
        }
    }
    let tools = live_tools(shell);
    let (id, mut answer) = held(shell)?.preview(prepared, tools, way)?;
    if let (Value::Object(fields), Some(layout)) = (&mut answer, layout) {
        fields.insert(LAYOUT_IN_USE.to_owned(), layout);
    }
    shell.answer = answer.canonical();
    // SAFETY: the contract.
    unsafe { out_id.write(id) };
    Ok(())
}

/// Writes the preview `id` once the solver has confirmed it, puts it in force and answers as [`m6h_overlay_lay`], with
/// `layout`, the id of the layout to show, when a script's change names one. Any
/// other id than the last preview's is refused, and so is a file or registered tool set that changed since; the overlay
/// in force then stays unless the write was already published and only the final folder sync failed.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_commit(handle: *mut ShellHost, id: u64) -> i32 {
    // SAFETY: the contract.
    unsafe { with_host(handle, |shell| commit_with_hook(shell, id, &mut |_| Ok(()))) }
}
