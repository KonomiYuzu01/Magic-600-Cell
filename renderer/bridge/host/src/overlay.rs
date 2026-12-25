//! The customisation overlay (K2's package C1) and the check of the kernel zone's files, over [`c600_overlay`].
//!
//! The host calls [`start`] once, at the end of [`crate::m6h_create`]: it starts the check of the kernel's files on a
//! thread of its own. It calls [`specs`] for every session it opens: a session opens only once that check has passed
//! ([`gate`]), and with the overlay's keys. A damaged overlay never fails either.
//!
//! The window then drives the overlay, in this order:
//!
//! 1. [`m6h_overlay_open`] reads the overlay file, or in safe mode leaves it alone; [`m6h_overlay_state`] says what was
//!    found, with the one line to say.
//! 2. [`m6h_overlay_lay`] lays it over the product that the window describes, and answers the layouts, the keys and the
//!    theme values in force. An open session gets its keys at once.
//! 3. [`m6h_overlay_preview`] or [`m6h_overlay_undo`] answers what a write would change; [`m6h_overlay_commit`] writes it
//!    once the solver has confirmed it, and answers what [`m6h_overlay_lay`] does.
//!
//! The answers are JSON ([`crate::m6h_answer`]) with `version` [`OVERLAY_VERSION`]. A fault of the overlay's own is in an
//! answer or in a refusal's message, which name files and never a folder. The exports' C# declarations belong in
//! `HostLibrary.Overlay.cs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use c600_input::BindingSpec;
use c600_kernel::json::{self, Value};
use c600_kernel::parallel::Background;
use c600_kernel::Kernel;
use c600_overlay::kernel::{check, Changed};
use c600_overlay::{changes, lay, Binding, Dropped, Found, Laid, Layout, Overlay as File, Prepared, Product, Store};

use crate::results::{refused, Refusal};
use crate::turns::{self, Puzzle};
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

/// The version field of every JSON object this module answers.
pub const OVERLAY_VERSION: i64 = 1;

/// The code of a session that does not open because a kernel file is not the one that was built.
pub const KERNEL_CHANGED: &str = "m6h:kernel.changed";
/// The code of an overlay call that is refused.
pub const REFUSED: &str = "m6h:overlay.refused";

/// The overlay a handle holds.
#[derive(Default)]
pub struct Overlay {
    checked: Arc<OnceLock<Result<Option<usize>, Changed>>>,
    checking: Mutex<Option<Background<()>>>,
    store: Option<Store>,
    product: Option<Product>,
    laid: Option<Laid>,
    /// The last preview and its id, until it is used.
    prepared: Option<(u64, Prepared)>,
    previews: u64,
}

/// Starts the check of the program's files beside `assets`, the folder that the kernel was loaded from.
pub fn start(assets: &Path, _kernel: &Kernel) -> Result<Overlay, Refusal> {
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
        let _ = checked.set(check(&build));
    });
    *overlay.checking.lock().unwrap_or_else(PoisonError::into_inner) = Some(job);
    Ok(overlay)
}

/// Waits for the check of the kernel's files, and refuses when one is not the file that was built or when the check
/// did not finish.
pub fn gate(overlay: &Overlay) -> Result<(), Refusal> {
    if let Some(job) = overlay.checking.lock().unwrap_or_else(PoisonError::into_inner).take() {
        job.join();
    }
    match overlay.checked.get() {
        Some(Ok(_)) => Ok(()),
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

fn puzzle_index(puzzle: Puzzle) -> usize {
    match puzzle {
        Puzzle::JumbleOff => 0,
        Puzzle::JumbleOn => 1,
    }
}

/// `specs`, the built-in key bindings of `puzzle`, with the overlay's changes.
pub fn specs(overlay: &Overlay, puzzle: Puzzle, specs: &[BindingSpec]) -> Result<Vec<BindingSpec>, Refusal> {
    gate(overlay)?;
    Ok(overlay.laid.as_ref().map_or_else(|| specs.to_vec(), |laid| laid.router[puzzle_index(puzzle)].clone()))
}

impl Overlay {
    fn store(&self) -> Result<&Store, Failure> {
        self.store.as_ref().ok_or_else(|| refuse("the overlay is not open"))
    }

    /// `file` over the product, or a refusal when the window has not described it yet.
    fn over(&self, file: &File) -> Result<Laid, Failure> {
        self.product.as_ref().map(|product| lay(product, file)).ok_or_else(|| refuse("the overlay is not laid yet"))
    }

    /// Keeps `prepared` as the one preview and answers what it changes.
    fn preview(&mut self, prepared: Prepared) -> Result<(u64, Value), Failure> {
        let (now, then) = (self.over(self.store()?.overlay())?, self.over(prepared.overlay())?);
        self.previews += 1;
        self.prepared = Some((self.previews, prepared));
        let changes = changes(&now, &then).into_iter().map(|change| {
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

    fn state(&self) -> Value {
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
            ("line", or_null(found.and_then(Found::line).as_deref())),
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

/// Gives an open session the keys of `laid`; the keys that its own tools registered stay. A map that the router
/// refuses changes nothing.
fn rebind(shell: &mut ShellHost, laid: &Laid) -> Result<(), Failure> {
    shell.drain_keys()?;
    let before = shell.overlay.as_ref().and_then(|overlay| overlay.laid.as_ref()).map(|laid| laid.router.clone());
    let Some(turns) = shell.turns.as_mut() else { return Ok(()) };
    let puzzle = turns.puzzle();
    let before = before.map_or_else(|| turns::specs(puzzle), |mut router| router.swap_remove(puzzle_index(puzzle)));
    let mut specs = laid.router[puzzle_index(puzzle)].clone();
    specs.extend(turns.bindings().iter().filter(|spec| !before.contains(spec)).cloned());
    match specs == turns.bindings() {
        true => Ok(()),
        false => turns.rebind(specs).map_err(refuse),
    }
}

/// Opens the overlay in `folder` (UTF-8, `folder_len` bytes), a folder of the user zone that need not exist, once in the
/// handle's life. A file that cannot be used is set aside in that folder, and the call still succeeds. With `safe_mode`
/// not 0 nothing is read or written there, and every later write is refused. Answers as [`m6h_overlay_state`].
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
/// `used` or `set-aside`; `line` is the sentence to say once, or null; `overlay` is the overlay in force as its file has
/// it; `digest` is the laid result's, null before [`m6h_overlay_lay`]; `kernel` is `{"state", "part"}` with the state
/// `checking`, `checked`, `unlisted` (a development checkout) or `changed`, and the changed part. The call waits for
/// nothing.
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
            let product = utf8(product, product_len, "product description")?;
            let mut product = Product::parse(product.as_bytes())
                .map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the product description: {fault}")))?;
            product.router = [Puzzle::JumbleOff, Puzzle::JumbleOn].map(turns::specs).to_vec();
            let empty = File::default();
            let laid = lay(&product, held(shell)?.store.as_ref().map_or(&empty, Store::overlay));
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
            let file = File::parse(utf8(overlay, overlay_len, "overlay")?.as_bytes());
            let file = file.map_err(|fault| (M6H_E_INVALID_ARGUMENT, format!("the overlay: {fault}")))?;
            let prepared = held(shell)?.store()?.prepare(file).map_err(refuse)?;
            show(shell, prepared, out_id)
        })
    }
}

/// Prepares the way back to the overlay before the last write, as [`m6h_overlay_preview`] prepares a write. Undoing
/// twice is a redo.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `out_id` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_undo(handle: *mut ShellHost, out_id: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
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
    let (id, answer) = held(shell)?.preview(prepared)?;
    shell.answer = answer.canonical();
    // SAFETY: the contract.
    unsafe { out_id.write(id) };
    Ok(())
}

/// Writes the preview `id` once the solver has confirmed it, puts it in force and answers as [`m6h_overlay_lay`]. Any
/// other id than the last preview's is refused, and so is a file that changed since; the overlay in force then stays.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_overlay_commit(handle: *mut ShellHost, id: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let overlay = held(shell)?;
            let prepared = overlay.prepared.take_if(|(last, _)| *last == id);
            let (_, prepared) = prepared.ok_or_else(|| refuse("this is not the last preview"))?;
            let laid = overlay.over(prepared.overlay())?;
            // The session's keys first: when the router refuses them, nothing is written.
            rebind(shell, &laid)?;
            let overlay = held(shell)?;
            let before = overlay.laid.replace(laid.clone());
            let written = overlay.store.as_mut().map_or(Ok(()), |store| store.commit(prepared));
            if let Err(message) = written {
                if let Some(before) = before {
                    rebind(shell, &before)?;
                    held(shell)?.laid = Some(before);
                }
                return Err(refuse(message));
            }
            shell.answer = answer(&laid).canonical();
            Ok(())
        })
    }
}
