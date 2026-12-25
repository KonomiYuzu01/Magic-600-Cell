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
//! The answers are JSON ([`crate::m6h_answer`]) with `version` [`OVERLAY_VERSION`]. A fault of the overlay's own is in an
//! answer or in a refusal's message, which name files and never a folder. The exports' C# declarations belong in
//! `HostLibrary.Overlay.cs`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_input::BindingSpec;
use c600_kernel::json::{self, Value};
use c600_kernel::parallel::Background;
use c600_kernel::Kernel;
use c600_overlay::kernel::{check, Changed, Verified};
use c600_overlay::{
    changes, lay, Binding, Dropped, Found, Laid, Layout, Overlay as File, Prepared, Product, Store, WriteStep,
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

type LiveTools = (Option<Puzzle>, Vec<BindingSpec>);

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
    /// The last preview, its id, and the live registered tool bindings when the preview was made.
    prepared: Option<(u64, Prepared, LiveTools)>,
    previews: u64,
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

/// The open session's puzzle and its live registered tool bindings, identified by origin.
fn live_tools(shell: &ShellHost) -> LiveTools {
    match shell.turns.as_ref() {
        Some(turns) => (
            Some(turns.puzzle()),
            turns.bindings().iter().filter(|spec| is_tool_binding(spec)).cloned().collect(),
        ),
        None => (None, Vec::new()),
    }
}

/// `product` with `tools` attached to the open session's puzzle so `lay()` checks each overlay binding against them.
fn with_tools(product: &Product, tools: &LiveTools) -> Product {
    let mut next = product.clone();
    next.tool_bindings = vec![Vec::new(); next.router.len()];
    if let Some(puzzle) = tools.0 {
        let idx = puzzle_index(puzzle);
        if idx < next.tool_bindings.len() {
            next.tool_bindings[idx] = tools.1.clone();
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

    /// Keeps `prepared` as the one preview (pinned to `tools`) and answers what it changes against the state that was
    /// really applied (`self.laid`), never recomputing the baseline from today's tools.
    fn preview(&mut self, prepared: Prepared, tools: LiveTools) -> Result<(u64, Value), Failure> {
        let _ = self.store()?;
        let now = self.laid.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
        let then = self.over(prepared.overlay(), &tools)?;
        let diff = changes(now, &then);
        self.previews += 1;
        self.prepared = Some((self.previews, prepared, tools));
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

    fn state(&mut self) -> Value {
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
        ])
    }
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn refuse(message: impl Into<String>) -> Failure {
    refused(Refusal::new(REFUSED, message))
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

/// Commits preview `id` with an optional write-step hook for crash and sync-failure testing.
pub fn commit_with_hook(
    shell: &mut ShellHost,
    id: u64,
    hook: &mut dyn FnMut(WriteStep) -> io::Result<()>,
) -> Result<(), Failure> {
    shell.drain_keys()?;
    let current_tools = live_tools(shell);
    let overlay = held(shell)?;
    let prepared = overlay.prepared.take_if(|(last, _, _)| *last == id);
    let (_, prepared, preview_tools) = prepared.ok_or_else(|| refuse("this is not the last preview"))?;
    if current_tools != preview_tools {
        return Err(refuse("registered tool bindings changed after this preview was made"));
    }
    let laid = overlay.over(prepared.overlay(), &current_tools)?;
    // The session's keys first: when the router refuses them, nothing is written.
    rebind(shell, &laid)?;
    let overlay = held(shell)?;
    let before = overlay.laid.replace(laid.clone());
    let written = overlay.store.as_mut().map_or(Ok(()), |store| store.commit_with_hook(prepared, hook));
    if let Err(error) = written {
        if !error.published {
            if let Some(before) = before {
                rebind(shell, &before)?;
                held(shell)?.laid = Some(before);
            }
        } else {
            // The new overlay is already published on disk; keep live keys and laid state aligned with disk.
            shell.answer = answer(&laid).canonical();
        }
        return Err(refuse(error.message));
    }
    shell.answer = answer(&laid).canonical();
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
            shell.answer = held(shell)?.state().canonical();
            Ok(())
        })
    }
}

/// What the handle knows now ([`crate::m6h_answer`]):
/// `{"version", "safe_mode", "file", "line", "overlay", "digest", "kernel"}`. `file` is `not-open`, `safe-mode`, `none`,
/// `used` or `set-aside`; `line` is the sentence to say once, or null after it has been delivered; `overlay` is the
/// overlay in force as its file has it; `digest` is the laid result's, null before [`m6h_overlay_lay`]; `kernel` is
/// `{"state", "part"}` with the state `checking`, `checked`, `unlisted` (a development checkout) or `changed`, and the
/// changed part. The call waits for nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.answer = held(shell)?.state().canonical();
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
            Ok(())
        })
    }
}

/// Prepares a write of `overlay` (UTF-8, `overlay_len` bytes: a whole overlay file) in the place of any earlier preview,
/// and writes nothing. `*out_id` gets the preview's id. Answers `{"version", "id", "digest", "changes", "dropped"}`
/// ([`crate::m6h_answer`]), each change as `{"place", "before", "after"}` with null for nothing. An overlay that breaks
/// the format answers [`M6H_E_INVALID_ARGUMENT`] with the place of the fault.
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
            let file = File::parse(utf8(overlay, overlay_len, "overlay")?.as_bytes());
            let file = file.map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {fault}")))?;
            let prepared = held(shell)?.store()?.prepare(file).map_err(refuse)?;
            show(shell, prepared, out_id)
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
            let prepared = held(shell)?.store()?.undo().map_err(refuse)?;
            show(shell, prepared, out_id)
        })
    }
}

/// Answers the preview of `prepared`.
///
/// # Safety
///
/// `out_id` is null or writable.
unsafe fn show(shell: &mut ShellHost, prepared: Prepared, out_id: *mut u64) -> Result<(), Failure> {
    if out_id.is_null() {
        return Err((M6H_E_INVALID_ARGUMENT, "a null preview id".to_owned()));
    }
    let tools = live_tools(shell);
    let (id, answer) = held(shell)?.preview(prepared, tools)?;
    shell.answer = answer.canonical();
    // SAFETY: the contract.
    unsafe { out_id.write(id) };
    Ok(())
}

/// Writes the preview `id` once the solver has confirmed it, puts it in force and answers as [`m6h_overlay_lay`]. Any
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
