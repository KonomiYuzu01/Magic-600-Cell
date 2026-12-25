//! Durable solves. The diagnostics/measurement path remains m6h_open_session.
//! m6h_lifecycle takes an explicit folder and never interprets an absent name as
//! permission to create, reset or copy a fixture. A new solve may use the user root.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use c600_command::{CommandLayer, Error, Fate, History, Profile, Receipt, Secret, Shell, Status, Table};
use c600_digest::sha256_hex;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::{PendingOpen, SessionDisk};
use c600_session::disk::FsDisk;
use c600_session::{sessions_root, sync_directory, JournalStore};

use crate::results::{Refusal, Step};
use crate::turns::{checked_menu, Head, Opening, Puzzle, Turns};
use crate::{fixture, preload, utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

const INVENTORY: &str = "workspace.json";
const BUILDING: &str = "creating";
const PREVIOUS: &str = "previous";
const UNREPORTED: &str = "unfinished-step";
const MAX_INVENTORY_BYTES: usize = 16 * 1024 * 1024;

#[cfg(windows)]
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        h_algorithm: *mut std::ffi::c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;
}

thread_local! {
    static FAIL_WRITE_AT: Cell<usize> = const { Cell::new(0) };
    static WRITE_COUNT: Cell<usize> = const { Cell::new(0) };
    static FAIL_RANDOM: Cell<bool> = const { Cell::new(false) };
}

/// Test hook: fail the `fail_at`-th (1-based) host write on this thread (`0` disables faults)
/// and return how many host writes ran since the last reset.
#[doc(hidden)]
pub fn reset_write_fault(fail_at: usize) -> usize {
    FAIL_WRITE_AT.with(|f| f.set(fail_at));
    WRITE_COUNT.with(|c| c.replace(0))
}

/// Test hook: force the host's OS random source on this thread to return an error.
#[doc(hidden)]
pub fn set_random_fault(fail: bool) {
    FAIL_RANDOM.with(|f| f.set(fail));
}

fn check_write() -> io::Result<()> {
    let step = WRITE_COUNT.with(|c| {
        let next = c.get() + 1;
        c.set(next);
        next
    });
    if FAIL_WRITE_AT.with(|f| f.get()) == step {
        return Err(io::Error::other(format!("injected host write failure at step {step}")));
    }
    Ok(())
}

#[cfg(windows)]
fn os_random_bytes() -> io::Result<[u8; 32]> {
    if FAIL_RANDOM.with(|f| f.get()) {
        return Err(io::Error::other("injected random source failure"));
    }
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG = 0x0000_0002; hAlgorithm must be NULL.
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let mut bytes = [0u8; 32];
    // SAFETY: `bytes` is 32 writable bytes; null algorithm handle selects the system-preferred RNG.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(io::Error::other(format!("BCryptGenRandom failed: status 0x{:08x}", status as u32)));
    }
    Ok(bytes)
}

#[cfg(not(windows))]
fn os_random_bytes() -> io::Result<[u8; 32]> {
    if FAIL_RANDOM.with(|f| f.get()) {
        return Err(io::Error::other("injected random source failure"));
    }
    c600_session::random_bytes()
}

#[derive(Default)]
pub struct Lifecycle {
    active: Option<Place>,
    suspended: Option<(Place, String)>,
    origins: BTreeMap<PathBuf, Origin>,
    exact: Option<Arc<Exact>>,
    opening: Option<(String, Receipt)>,
    notice: Option<(PathBuf, String)>,
}

#[derive(Clone)]
struct Origin {
    folder: PathBuf,
    menu: PathBuf,
    // Only the exact epochs accepted here may follow the checkpoint on a retry.
    epochs: Vec<u8>,
}

#[derive(Clone)]
struct Place {
    folder: PathBuf,
    menu: PathBuf,
    disk: SessionDisk,
    workspace: Value,
    /// Whether this start requires an earlier solve, even if the copy is missing.
    has_previous: bool,
    /// The undo target for undoing `session.new`: `Some(2)` when created with `puzzle: "jumble-on"`
    /// (`session.new` at 1 + `jumble.on` at 2), `Some(1)` for `jumble-off`, or `None`.
    new_undo_target: Option<u64>,
}

impl Place {
    fn undoes_start(&self, target: u64) -> bool {
        (self.has_previous && target == 1) || (target == 2 && self.new_undo_target == Some(2))
    }
}

struct Ready {
    place: Place,
    turns: Turns,
    head: Head,
    receipt: Receipt,
    pending: PendingOpen,
    torn_journal: Option<Vec<u8>>,
}

struct RouteOutcome {
    receipt: Receipt,
    torn_recovery: Option<PathBuf>,
}

impl Lifecycle {
    /// A size probe or an overwritten answer is not delivery. Leave the
    /// marker for the next open if the caller never read the notice.
    pub(super) fn delivered(&mut self, answer: &str) {
        let Some((folder, digest)) = &self.notice else { return };
        if self.active.as_ref().is_some_and(|p| folder.parent() == Some(&p.folder))
            && sha256_hex(answer.as_bytes()) == *digest
        {
            if fs::remove_file(folder.join(UNREPORTED)).is_ok() {
                let _ = sync_directory(folder);
            }
        }
        self.notice = None;
    }

    pub(super) fn durable(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn describe_opening(&mut self, step: &mut Step) {
        if let Some((row, receipt)) = self.opening.take() {
            step.row = Some(row);
            step.command = Some(receipt.command);
            step.request = Some(receipt.request);
            step.status = Some(receipt.status.name());
        }
    }
}

pub fn secret(_folder: &Path) -> Result<Secret, Refusal> {
    Secret::from_os(os_random_bytes)
        .map_err(|_| Refusal::new("m6h:session.random", "no operating system random source"))
}

// P1's hooks for measured and externally installed sessions.
pub fn opened(_state: &mut Lifecycle, _folder: &Path, _puzzle: Puzzle) -> Result<(), Refusal> {
    Ok(())
}

pub fn closing(state: &mut Lifecycle) -> Result<(), Refusal> {
    state.active = None;
    state.suspended = None;
    Ok(())
}

fn fail(reason: impl ToString) -> Failure {
    (M6H_E_SESSION, reason.to_string())
}
fn invalid(reason: impl ToString) -> Failure {
    (M6H_E_INVALID_ARGUMENT, reason.to_string())
}
fn store_error(e: c600_command::Error) -> Failure {
    fail(format!("{}: {}", e.code, e.detail))
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str().filter(|s| !s.is_empty())
}
fn id() -> Result<String, Failure> {
    Ok(sha256_hex(&os_random_bytes().map_err(fail)?))
}
fn path_text(path: &Path) -> Result<&str, Failure> {
    path.to_str().ok_or_else(|| fail("the session path is not UTF-8"))
}
fn resolved(path: &Path) -> Result<PathBuf, Failure> {
    if !path.is_absolute() {
        return Err(fail("use an absolute session folder"));
    }
    let folder = path.canonicalize().map_err(fail)?;
    // Keep ordinary drive paths in the same spelling at the C boundary.
    #[cfg(windows)]
    if let Some(drive) = path_text(&folder)?.strip_prefix(r"\\?\") {
        if Path::new(drive).is_absolute() {
            return Ok(PathBuf::from(drive));
        }
    }
    Ok(folder)
}

fn writable_solve(folder: &Path) -> Result<(), Failure> {
    if folder.ancestors().any(|p| {
        p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(PREVIOUS))
            && p.parent().is_some_and(|parent| parent.join("journal").is_file())
    }) {
        return Err(fail("the previous recovery copy is for inspection only"));
    }
    Ok(())
}
fn checked(receipt: Receipt) -> Result<Receipt, Failure> {
    match &receipt.status {
        Status::Committed(_) | Status::Accepted | Status::Completed(_) => Ok(receipt),
        Status::Failed(e) | Status::Refused(e) => Err(store_error(e.clone())),
        other => Err(fail(format!("the session action was {}", other.name()))),
    }
}

fn exclusive(path: &Path, bytes: &[u8]) -> io::Result<()> {
    check_write()?;
    let mut file = File::create_new(path)?;
    check_write()?;
    file.write_all(bytes)?;
    check_write()?;
    file.sync_all()
}

fn sync_dir(path: &Path) -> io::Result<()> {
    check_write()?;
    sync_directory(path)
}

/// Only directories won by this create_dir are disposable. Publish last, under lock.
/// An interruption before publication leaves a marked, inadmissible destination.
struct Creating(Option<PathBuf>);

impl Creating {
    fn new(path: &Path) -> Result<Self, Failure> {
        check_write().map_err(fail)?;
        fs::create_dir(path).map_err(fail)?;
        let guard = Self(Some(path.to_owned()));
        exclusive(&path.join(BUILDING), &[]).map_err(fail)?;
        sync_dir(path).map_err(fail)?;
        sync_dir(path.parent().unwrap_or(Path::new("."))).map_err(fail)?;
        Ok(guard)
    }

    fn publish(&mut self) -> Result<(), Failure> {
        let folder = self.0.as_ref().ok_or_else(|| fail("session already published"))?;
        sync_dir(folder).map_err(fail)?;
        check_write().map_err(fail)?;
        fs::remove_file(folder.join(BUILDING)).map_err(fail)?;
        sync_dir(folder).map_err(fail)?;
        self.0 = None;
        Ok(())
    }
}

impl Drop for Creating {
    fn drop(&mut self) {
        if let Some(folder) = &self.0 {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

// No file name supplied by an editor or a session record becomes a write grant.
// Copy just the journal, immutable objects and inventory, never logs or earlier backups.
fn checkpoint(source: &Path, destination: &Path) -> Result<(), Failure> {
    let mut guard = Creating::new(destination)?;
    let objects = destination.join("objects");
    check_write().map_err(fail)?;
    fs::create_dir(&objects).map_err(fail)?;
    for entry in fs::read_dir(source.join("objects")).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| fail("invalid object name"))?;
        if !hex(name) {
            continue;
        }
        if !entry.file_type().map_err(fail)?.is_file() {
            return Err(fail("invalid session object"));
        }
        let bytes = fs::read(entry.path()).map_err(fail)?;
        if sha256_hex(&bytes) != name {
            continue;
        } // An unreferenced interrupted object.
        exclusive(&objects.join(name), &bytes).map_err(fail)?;
    }
    sync_dir(&objects).map_err(fail)?;
    if destination.file_name() != Some(PREVIOUS.as_ref()) {
        exclusive(&destination.join("lock"), &[]).map_err(fail)?;
    }
    if source.join(INVENTORY).try_exists().map_err(fail)? {
        exclusive(&destination.join(INVENTORY), &fs::read(source.join(INVENTORY)).map_err(fail)?).map_err(fail)?;
    }
    exclusive(&destination.join("journal"), &fs::read(source.join("journal")).map_err(fail)?).map_err(fail)?;
    let backup = SessionDisk::read_only(destination).map_err(store_error)?;
    intact(&backup)?;
    guard.publish()
}

/// Keep a verbatim copy of a torn journal's bytes in a recovery folder before cutting the torn end.
fn save_torn_backup(destination: &Path, journal_bytes: &[u8]) -> Result<(), Failure> {
    let mut guard = Creating::new(destination)?;
    exclusive(&destination.join("journal"), journal_bytes).map_err(fail)?;
    exclusive(&destination.join(UNREPORTED), &[]).map_err(fail)?;
    guard.publish()
}

fn intact(disk: &SessionDisk) -> Result<History, Failure> {
    let history = disk.inspect().map_err(store_error)?;
    if let Some(e) = history.damaged {
        return Err(store_error(e));
    }
    if history.genesis.profile != Profile::Solving {
        return Err(fail("the session profile is not solving"));
    }
    Ok(history)
}

fn hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn empty_inventory() -> Value {
    json::object([
        ("active", Value::Null),
        ("tabs", Value::Array(vec![])),
        ("preferences", Value::Null),
        ("start_actions", Value::Array(vec![])),
    ])
}

/// File references are opaque. The trusted editor supplies the disk versions to compare;
/// an imported session is never authority to read a path.
fn inventory(value: &Value) -> Result<(), Failure> {
    let bad = || fail("invalid session document inventory");
    let mut ids = BTreeSet::new();
    for tab in value.get("tabs").and_then(Value::as_array).ok_or_else(bad)? {
        let id = field(tab, "id").ok_or_else(bad)?;
        if !ids.insert(id)
            || tab.get("text").and_then(Value::as_str).is_none()
            || !matches!(tab.get("dirty"), Some(Value::Bool(_)))
            || !matches!(
                (tab.get("file"), tab.get("saved")),
                (Some(Value::Null), Some(Value::Null)) | (Some(Value::String(_)), Some(Value::String(_)))
            )
            || tab.get("saved").and_then(Value::as_str).is_some_and(|s| !hex(s))
        {
            return Err(bad());
        }
    }
    match value.get("active") {
        Some(Value::Null) => (),
        Some(Value::String(id)) if ids.contains(id.as_str()) => (),
        _ => return Err(bad()),
    }
    if value.get("start_actions").and_then(Value::as_array).is_none() {
        return Err(bad());
    }
    Ok(())
}

fn workspace(turns: &mut Turns, value: Value) -> Result<Value, Failure> {
    inventory(&value)?;
    let menu = turns.pinned_menu().map_err(fail)?;
    let r = &turns.position().revision;
    let built = json::object([
        ("version", Value::Int(1)),
        ("session", text(&r.session)),
        ("identity", text(&r.identity)),
        ("set", text(&menu.identity)),
        ("order", text(&menu.order)),
        ("sha256", text(&sha256_hex(value.canonical().as_bytes()))),
        ("inventory", value),
    ]);
    if built.canonical().len() > MAX_INVENTORY_BYTES {
        return Err(fail("session inventory exceeds size limit"));
    }
    Ok(built)
}

/// Atomically replace `workspace.json` and update `place.workspace` immediately after the rename
/// succeeds, so a subsequent `sync_directory` failure never leaves in-memory state stale.
fn save(place: &mut Place, workspace: Value) -> Result<(), Failure> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let bytes = workspace.canonical();
    if bytes.len() > MAX_INVENTORY_BYTES {
        return Err(fail("session inventory exceeds size limit"));
    }
    let tmp =
        place.folder.join(format!(".workspace-{}-{}", std::process::id(), WRITES.fetch_add(1, Ordering::Relaxed)));
    check_write().map_err(fail)?;
    let mut file = File::create_new(&tmp).map_err(fail)?;
    let write = check_write()
        .and_then(|()| file.write_all(bytes.as_bytes()))
        .and_then(|()| check_write())
        .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = write.and_then(|()| check_write()).and_then(|()| fs::rename(&tmp, place.folder.join(INVENTORY))) {
        let _ = fs::remove_file(&tmp);
        return Err(fail(e));
    }
    place.workspace = workspace;
    sync_dir(&place.folder).map_err(fail)
}

fn load_workspace(folder: &Path, turns: &mut Turns) -> Result<Value, Failure> {
    let path = folder.join(INVENTORY);
    if !path.try_exists().map_err(fail)? {
        return workspace(turns, empty_inventory());
    }
    let meta = path.symlink_metadata().map_err(fail)?;
    if !meta.is_file() {
        return Err(fail("invalid inventory file"));
    }
    if meta.len() > MAX_INVENTORY_BYTES as u64 {
        return Err(fail("session inventory exceeds size limit"));
    }
    let stored = json::parse(&fs::read(path).map_err(fail)?).map_err(|_| fail("damaged session inventory"))?;
    let value = stored.get("inventory").ok_or_else(|| fail("unknown inventory format"))?;
    if workspace(turns, value.clone())? != stored {
        return Err(fail("foreign or newer inventory, model or twist menu"));
    }
    Ok(stored)
}

fn load_exact(shell: &mut ShellHost) -> Result<Arc<Exact>, Failure> {
    if shell.lifecycle.exact.is_none() {
        let exact = match shell.exact.take() {
            Some(load) => preload::exact_result(load.join()),
            None => preload::load_exact(&shell.assets),
        }
        .map_err(fail)?;
        shell.lifecycle.exact = Some(exact);
    }
    shell.lifecycle.exact.clone().ok_or_else(|| fail("the exact model did not load"))
}

// Replay under the original lock (or read-only disk). No epoch or cut reaches disk unless Ready is accepted.
fn prepare(
    shell: &mut ShellHost,
    folder: &Path,
    menu: &Path,
    disk: SessionDisk,
    allow_torn: bool,
) -> Result<Ready, Failure> {
    let (history, torn_journal) = if allow_torn {
        let (history, torn) = disk.inspect_for_resume().map_err(store_error)?;
        if let Some(e) = history.damaged {
            return Err(store_error(e));
        }
        if history.genesis.profile != Profile::Solving {
            return Err(fail("the session profile is not solving"));
        }
        (history, torn)
    } else {
        (intact(&disk)?, None)
    };
    let session = &history.genesis.session;
    if session.is_empty() {
        return Err(fail("missing session identity"));
    }
    let gate = shell.gate()?;
    let exact = load_exact(shell)?;
    let pending = if torn_journal.is_some() { disk.prepare_torn() } else { disk.prepare() };
    let mut turns = Turns::resume_from(
        Opening {
            kernel: shell.kernel.clone(),
            exact: Box::new(move || Ok(exact)),
            folder,
            menu_file: menu,
            overlay: shell.overlay.as_ref(),
            gate: &gate,
            disk: None,
        },
        Some(pending.clone()),
    )
    .map_err(fail)?;
    turns.layer().map_err(fail)?.enable_journal_exit();
    let receipt = checked(turns.invoke("session.resume", json::object([("session", text(session))])).map_err(fail)?)?;
    let pinned = turns.pinned_menu().map_err(fail)?;
    for t in &history.transactions {
        for rotation in t.rotation.iter().chain(&t.rotations) {
            if let Some(Value::Object(pin)) = rotation.get("binding").and_then(|b| b.get("menu")) {
                if pin.get("set").and_then(Value::as_str) != Some(&pinned.identity)
                    || pin.get("order").and_then(Value::as_str) != Some(&pinned.order)
                {
                    return Err(fail("the session used a different twist menu"));
                }
            }
        }
    }
    let head = turns.head().map_err(fail)?;
    let pos = turns.position();
    let expected = history.transactions.last().map_or(&history.genesis.digest, |t| &t.post);
    if pos.order != history.transactions.len() as u64 || pos.revision.digest != *expected || head.digest() != *expected
    {
        return Err(fail("the replay did not reach the recorded head"));
    }
    let workspace = load_workspace(folder, &mut turns)?;
    if history.transactions.first().is_some_and(|t| matches!(t.row.as_str(), "session.new" | "session.practice"))
        && !folder.join(BUILDING).try_exists().map_err(fail)?
        && !folder.join(INVENTORY).try_exists().map_err(fail)?
    {
        return Err(fail("missing session inventory"));
    }
    let has_previous = history.transactions.first().is_some_and(|t| t.row == "session.new")
        && (shell.lifecycle.origins.contains_key(folder)
            || folder.join(PREVIOUS).try_exists().map_err(fail)?
            || !folder.join("start").join("journal").is_file());
    let new_undo_target = match history.transactions.first() {
        Some(first) if first.row == "session.new" => {
            if history.transactions.get(1).is_some_and(|second| second.row == "jumble.on" && second.command == "start/2")
            {
                Some(2)
            } else {
                Some(1)
            }
        }
        _ => None,
    };
    let place = Place { folder: folder.into(), menu: menu.into(), disk, workspace, has_previous, new_undo_target };
    Ok(Ready { place, turns, head, receipt, pending, torn_journal })
}

fn invoke(shell: &mut ShellHost, row: &str, args: Value) -> Result<Receipt, Failure> {
    let answer = shell.turns()?.invoke(row, args);
    shell.reconcile();
    checked(answer.map_err(fail)?)
}

/// [`Services::drafts`](crate::services::Services::drafts) of the open session, for the answer of the row that opened it.
fn drafts(shell: &mut ShellHost) -> Value {
    shell.turns.as_mut().map_or(Value::Null, |turns| turns.services().drafts())
}

fn install(shell: &mut ShellHost, row: &str, ready: Ready) -> Receipt {
    if shell.turns.is_some() {
        shell.finish_retirement();
        let _ = shell.sync_preview();
    }
    shell.lifecycle.active = Some(ready.place);
    shell.lifecycle.opening = Some((row.to_owned(), ready.receipt.clone()));
    shell.install_session(ready.turns, ready.head);
    ready.receipt
}

fn open_existing(shell: &mut ShellHost, folder: &Path, menu: &Path) -> Result<RouteOutcome, Failure> {
    if shell.turns.is_some() && shell.lifecycle.active.is_none() {
        return Err(fail("a measured run cannot switch solves"));
    }
    let resolved_folder = resolved(folder)?;
    let folder = resolved_folder.as_path();
    writable_solve(folder)?;
    if folder.join(BUILDING).try_exists().map_err(fail)? {
        return Err(fail("unfinished session creation"));
    }
    let disk = SessionDisk::existing(folder).map_err(store_error)?;
    let ready = prepare(shell, folder, menu, disk, true)?;
    let mut torn_recovery = None;
    // A process can die after the cut and before delivering the answer.
    // Require a real recovery folder and a matching torn journal prefix.
    for entry in fs::read_dir(folder).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let backup = entry.path();
        if !entry.file_name().to_str().and_then(|s| s.strip_prefix("recovery-")).is_some_and(hex)
            || !entry.file_type().map_err(fail)?.is_dir()
            || !backup.join(UNREPORTED).try_exists().map_err(fail)?
            || backup.join(BUILDING).try_exists().map_err(fail)?
        {
            continue;
        }
        let bytes = fs::read(backup.join("journal")).map_err(fail)?;
        let scan = c600_session::journal::scan(&bytes);
        if scan.tail == c600_session::journal::Tail::Torn
            && ready
                .torn_journal
                .as_ref()
                .map_or_else(
                    || fs::read(folder.join("journal")).map(|live| live.starts_with(&bytes[..scan.end as usize])),
                    |raw| Ok(raw == &bytes),
                )
                .map_err(fail)?
        {
            torn_recovery = Some(backup);
            break;
        }
    }
    if let (None, Some(raw_bytes)) = (&torn_recovery, &ready.torn_journal) {
        let recovery = folder.join(format!("recovery-{}", id()?));
        save_torn_backup(&recovery, raw_bytes)?;
        torn_recovery = Some(recovery);
    }
    let mut cut = false;
    if let Err(e) = ready.pending.clone().accept_with_cut(ready.turns.position().revision.epoch, &mut cut) {
        let error = store_error(e);
        if cut || ready.torn_journal.is_none() {
            return Err(notice_error(shell, torn_recovery.as_deref(), error));
        }
        return Err(error);
    }
    let receipt = install(shell, "session.resume", ready);
    Ok(RouteOutcome { receipt, torn_recovery })
}

fn action(session: &str, fixture: Option<&str>) -> Value {
    let mut args = json::object([("session", text(session)), ("confirm", Value::Bool(true))]);
    if let (Value::Object(fields), Some(fixture)) = (&mut args, fixture) {
        fields.insert("fixture".into(), text(fixture));
    }
    args
}

// Rebuild a fixture from its absolute letters. No arbitrary row, workspace,
// protection or capability is imported from a fixture or executed at resume.
fn practice(turns: &mut Turns, fixture: &fixture::Fixture) -> Result<(), Failure> {
    if fixture.puzzle == Puzzle::JumbleOn {
        let revision = turns.revision_ref().map_err(fail)?;
        checked(turns.invoke("jumble.on", json::object([("revision", revision)])).map_err(fail)?)?;
    }
    for press in &fixture.committed {
        let Value::Object(mut args) = press.clone() else {
            return Err(fail("invalid fixture press"));
        };
        if args.contains_key("revision") {
            args.insert("revision".into(), turns.revision_ref().map_err(fail)?);
        }
        let row = if args.contains_key("letters") { "jumble.word.commit" } else { fixture.puzzle.twist_row() };
        checked(turns.invoke(row, Value::Object(args)).map_err(fail)?)?;
    }
    let (digest, orbits) = turns.preview_basis().map_err(fail)?;
    if digest != fixture.digest || !orbits.is_empty() {
        return Err(fail("the practice head or protection differs from its fixture"));
    }
    Ok(())
}

fn create(shell: &mut ShellHost, row: &str, args: &Value, menu: &Path) -> Result<RouteOutcome, Failure> {
    let puzzle = if row == "session.new" {
        match args.get("puzzle") {
            None => Puzzle::JumbleOff,
            Some(Value::String(name)) => {
                Puzzle::from_name(name).ok_or_else(|| fail("puzzle must be `jumble-off` or `jumble-on`"))?
            }
            Some(_) => return Err(fail("puzzle must be `jumble-off` or `jumble-on`")),
        }
    } else {
        Puzzle::JumbleOff
    };
    let session = id()?;
    let folder = match field(args, "session") {
        Some(path) => PathBuf::from(path),
        None if args.get("session").is_none() && row == "session.new" => {
            let root = sessions_root().map_err(fail)?;
            fs::create_dir_all(&root).map_err(fail)?;
            root.join(&session)
        }
        _ => return Err(fail("a new session folder is required")),
    };
    if !folder.is_absolute() {
        return Err(fail("use an absolute session folder"));
    }
    let parent = resolved(folder.parent().ok_or_else(|| fail("no parent folder"))?)?;
    let folder = parent.join(folder.file_name().ok_or_else(|| fail("no session folder name"))?);
    writable_solve(&folder)?;
    let source = shell.lifecycle.active.clone();
    if shell.turns.is_some() && source.is_none() {
        return Err(fail("a measured run cannot switch solves"));
    }
    if let Some(place) = &source {
        if parent.starts_with(&place.folder) {
            return Err(fail("choose a separate session folder"));
        }
    }
    let fixture = if row == "session.practice" {
        if source.is_none() {
            return Err(fail("practice requires an open solve"));
        }
        let path = field(args, "fixture").ok_or_else(|| fail("a practice fixture is required"))?;
        let fixture = fixture::read(Path::new(path)).map_err(fail)?;
        let parent = Path::new(path).parent().ok_or_else(|| fail("a practice fixture needs a parent folder"))?;
        let directory = parent.join(fixture::SESSION);
        if directory.join(BUILDING).try_exists().map_err(fail)? {
            return Err(fail("unfinished session creation"));
        }
        // Read immutable fixtures without opening or requiring a lock file and without any write.
        let disk = SessionDisk::read_only(&directory).map_err(store_error)?;
        let checked_fixture = prepare(shell, &directory, menu, disk, false)?;
        let history = intact(&checked_fixture.place.disk)?;
        if checked_fixture.turns.puzzle() != fixture.puzzle
            || checked_fixture.head.digest() != fixture.digest
            || !history.genesis.orbits.is_empty()
            || history.transactions.iter().any(|t| !t.orbits.is_empty())
            || history.genesis.digest != shell.kernel.solved().digest()
            || history.transactions.len() != fixture.committed.len() + usize::from(fixture.puzzle == Puzzle::JumbleOn)
        {
            return Err(fail("the practice fixture does not match its solving journal"));
        }
        Some(fixture)
    } else {
        None
    };
    // Checked before anything is written, so that a first `jumble.on` is made with the very menu that was checked.
    let exact = load_exact(shell)?;
    let first_menu = checked_menu(exact.clone(), menu, &shell.gate()?).map_err(fail)?;
    let press = action(&session, fixture.as_ref().map(|f| f.digest.as_str()));
    if source.is_some() {
        invoke(shell, row, press.clone())?;
    }

    let mut guard = Creating::new(&folder)?;
    let disk = SessionDisk::lock_disk(Box::new(FsDisk::new(&folder).map_err(fail)?)).map_err(store_error)?;
    let store = JournalStore::create(Box::new(disk.clone())).map_err(store_error)?;
    let launch = secret(&folder).map_err(fail)?;
    let mut layer = CommandLayer::new(
        shell.kernel.clone(),
        Table::h08(),
        launch.clone(),
        store,
        &session,
        shell.kernel.solved(),
        ProtectedSet::none(),
    );
    if let Some(e) = layer.recovery() {
        return Err(store_error(e.clone()));
    }
    if row == "session.new" {
        match &source {
            Some(from) => checkpoint(&from.folder, &folder.join(PREVIOUS))?,
            None => checkpoint(&folder, &folder.join("start"))?,
        }
    }
    let mut trusted = Shell::new(launch, "start");
    let receipt = checked(trusted.invoke(&mut layer, row, press).map_err(store_error)?)?;
    if row == "session.new" && puzzle == Puzzle::JumbleOn {
        layer.pin_menu(exact, first_menu).map_err(store_error)?;
        let revision = layer.revision().to_json();
        checked(trusted.invoke(&mut layer, "jumble.on", json::object([("revision", revision)])).map_err(store_error)?)?;
    }
    drop(layer);
    let mut ready = prepare(shell, &folder, menu, disk.clone(), false)?;
    if row == "session.new" && ready.turns.puzzle() != puzzle {
        return Err(fail("the new session did not open in the requested puzzle"));
    }
    ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
    if let Some(f) = &fixture {
        practice(&mut ready.turns, f)?;
        // Reopen at the actual puzzle for its router, then verify the durable fixture.
        drop(ready);
        ready = prepare(shell, &folder, menu, disk, false)?;
        if ready.turns.puzzle() != f.puzzle || ready.head.digest() != f.digest {
            return Err(fail("the practice journal did not replay to its fixture"));
        }
        ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
    }
    let mut initial = args.get("inventory").cloned().unwrap_or_else(empty_inventory);
    if let Value::Object(fields) = &mut initial {
        if let Some(pref) = source.as_ref().and_then(|p| p.workspace.get("inventory")?.get("preferences")) {
            fields.insert("preferences".into(), pref.clone());
        }
        if let Some(f) = &fixture {
            fields.insert("start_actions".into(), Value::Array(f.committed.clone()));
        }
    }
    let initial_ws = workspace(&mut ready.turns, initial)?;
    save(&mut ready.place, initial_ws)?;
    ready.receipt = receipt;
    guard.publish()?;
    if row == "session.new" {
        if let Some(from) = &source {
            shell.lifecycle.origins.insert(
                folder.clone(),
                Origin { folder: from.folder.clone(), menu: from.menu.clone(), epochs: Vec::new() },
            );
        }
    }
    if let (Some(place), Some(f)) = (source, fixture) {
        shell.lifecycle.suspended = Some((place, f.digest));
    }
    let receipt = install(shell, row, ready);
    Ok(RouteOutcome { receipt, torn_recovery: None })
}

fn leave(shell: &mut ShellHost, args: &Value) -> Result<RouteOutcome, Failure> {
    let (source, fixture) = shell.lifecycle.suspended.clone().ok_or_else(|| fail("no practice is open"))?;
    if field(args, "session") != Some(path_text(&source.folder)?) || field(args, "fixture") != Some(&fixture) {
        return Err(fail("the practice return does not name its solve and fixture"));
    }
    let mut ready = prepare(shell, &source.folder, &source.menu, source.disk, false)?;
    let press = action(&ready.turns.position().revision.session, Some(&fixture));
    ready.receipt = invoke(shell, "session.practice", press)?;
    ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
    shell.lifecycle.suspended = None;
    let receipt = install(shell, "session.practice", ready);
    Ok(RouteOutcome { receipt, torn_recovery: None })
}

pub(super) fn routed(shell: &ShellHost, row: &str, args: &Value) -> bool {
    let active = shell.lifecycle.active.as_ref();
    matches!(row, "session.new" | "session.reset" | "session.practice" | "session.resume")
        || (row == "session.undo"
            && active.is_some_and(|p| {
                let target = args.get("hint").and_then(|h| h.get("target")).and_then(Value::as_i64);
                target.and_then(|t| u64::try_from(t).ok()).is_some_and(|t| p.undoes_start(t))
            }))
        || (row == "session.rollback"
            && active.is_some_and(|p| {
                let target = args.get("hint").and_then(|h| h.get("target")).and_then(Value::as_i64);
                (p.has_previous && target == Some(0)) || (p.new_undo_target == Some(2) && matches!(target, Some(0 | 1)))
            }))
}

// Only a key that can undo the initial session switch (or jumble-on session.new pair) needs host participation.
// The normal router still decides focus, repetition, the hint and the action token.
pub(super) fn may_restore(shell: &ShellHost, key: &str) -> bool {
    if !shell.lifecycle.active.as_ref().is_some_and(|p| p.has_previous || p.new_undo_target == Some(2)) {
        return false;
    }
    let Some(chord) = c600_input::Chord::parse(key) else { return false };
    shell.turns.as_ref().is_some_and(|turns| {
        turns.bindings().iter().any(|b| {
            b.command == "session.undo"
                && b.sequence.last().and_then(|s| s.resolve(&c600_input::Layout::US)) == Some(chord)
        })
    })
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(e)),
    }
}

/// Lock and verify the earlier folder before arming the input. A prepared
/// epoch writes nothing until the router actually admits an opening undo.
fn previous(shell: &mut ShellHost, place: &Place) -> Result<Ready, Failure> {
    let backup = place.folder.join(PREVIOUS);
    if !backup.is_dir() || backup.join(BUILDING).try_exists().map_err(fail)? || !backup.join("journal").is_file() {
        return Err(fail("the recovery point for the earlier solve is missing or unfinished"));
    }
    let origin = shell
        .lifecycle
        .origins
        .get(&place.folder)
        .cloned()
        .ok_or_else(|| fail("cannot undo the new session after a restart; reopen the earlier solve directly"))?;
    if !origin.folder.is_dir() || origin.folder.join(BUILDING).try_exists().map_err(fail)? {
        return Err(fail("the earlier session folder is missing"));
    }
    let folder = resolved(&origin.folder)?;
    writable_solve(&folder)?;
    if folder != origin.folder {
        return Err(fail("the earlier session folder changed"));
    }
    let disk = SessionDisk::existing(&folder).map_err(store_error)?;
    let mut expected = fs::read(backup.join("journal")).map_err(fail)?;
    expected.extend_from_slice(&origin.epochs);
    if fs::read(folder.join("journal")).map_err(fail)? != expected
        || read_optional(&folder.join(INVENTORY))? != read_optional(&backup.join(INVENTORY))?
    {
        return Err(fail("the earlier session changed since the new session was created"));
    }
    prepare(shell, &folder, &origin.menu, disk, false)
}

pub(super) struct Switch {
    ready: Option<Ready>,
    epoch: Vec<u8>,
    outcome: Arc<Mutex<Option<Fate>>>,
}

/// How the open session's unsaved documents are named to the solver, if it has any: they go with it (K2 P3).
fn unsaved(shell: &mut ShellHost) -> Option<String> {
    let count = shell.turns.as_mut().map_or(0, |turns| turns.services().unsaved());
    (count > 0).then(|| format!("this session has unsaved documents ({count}): save or close them first"))
}

/// Refuses to end the open session, by its close or for another one, over its unsaved documents.
pub(super) fn nothing_unsaved(shell: &mut ShellHost) -> Result<(), Failure> {
    unsaved(shell).map_or(Ok(()), |why| Err(fail(format!("KN5:input.confirmation_required: {why}"))))
}

fn arm(shell: &mut ShellHost, target: u64) -> Result<Switch, Failure> {
    let place = shell.lifecycle.active.clone().ok_or_else(|| fail("no durable solve is open"))?;
    if place.has_previous {
        nothing_unsaved(shell)?;
    }
    let ready = place.has_previous.then(|| previous(shell, &place)).transpose()?;
    let epoch = ready.as_ref().and_then(|r| r.pending.epoch_frame()).unwrap_or_default();
    let opening = ready.as_ref().map(|r| (r.pending.clone(), r.turns.position().revision.epoch));
    let outcome = Arc::new(Mutex::new(None));
    let result = outcome.clone();
    let turns = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?;
    turns.layer().map_err(fail)?.arm_opening_undo(target, move |store, steps| {
        // A crash between acceptance and the undo leaves both solves whole.
        let fate = match opening.map(|(pending, epoch)| pending.accept(epoch)).transpose() {
            Err(error) => Fate::RolledBack(error),
            Ok(_) => store.undo_opening(steps),
        };
        *result.lock().unwrap() = Some(fate.clone());
        fate
    });
    Ok(Switch { ready, epoch, outcome })
}

fn undo_available(shell: &mut ShellHost) -> bool {
    shell.turns.as_mut().and_then(|t| t.layer().ok()).is_some_and(|layer| layer.availability("session.undo").is_ok())
}

pub(super) fn before_key(shell: &mut ShellHost, key: &str, repeat: bool) -> Result<Option<Switch>, Failure> {
    if repeat || shell.text_focus || !may_restore(shell, key) {
        return Ok(None);
    }
    let Some(place) = shell.lifecycle.active.as_ref() else { return Ok(None) };
    let Some(target) = shell.turns.as_ref().and_then(|t| t.position().moves.undo_target) else { return Ok(None) };
    if !place.undoes_start(target) || !undo_available(shell) {
        return Ok(None);
    }
    arm(shell, target).map(Some)
}

/// Only the writer for this input may complete a switch. No other input is
/// drained here and a dropped key cannot write an epoch or undo a record.
pub(super) fn after_key(shell: &mut ShellHost, switch: Option<Switch>) -> Result<bool, Failure> {
    let Some(Switch { ready, epoch, outcome }) = switch else { return Ok(false) };
    let turns = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?;
    turns.layer().map_err(fail)?.disarm_opening_undo();
    let result = outcome.lock().unwrap().take();
    if let Some(earlier) = &ready {
        let accepted = earlier.pending.epoch_frame().is_none();
        let uncertain =
            matches!(&result, Some(Fate::RolledBack(error)) if error.code == c600_command::code::COMMIT_FATE);
        if accepted || uncertain {
            let active = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no solve"))?;
            if let Some(origin) = shell.lifecycle.origins.get_mut(&active.folder) {
                // A failed sync may still have put this exact epoch on disk.
                // Compare the whole prefix again under lock on every retry.
                if accepted || fs::read(origin.folder.join("journal")).map_err(fail)?.ends_with(&epoch) {
                    origin.epochs.extend(epoch);
                }
            }
        }
    }
    match result {
        None => Ok(false),
        Some(Fate::RolledBack(error)) => Err(store_error(error)),
        Some(Fate::Unknown) => Err(fail("the opening undo has unknown_outcome and needs recovery")),
        Some(Fate::Durable) => {
            if let Some(error) = turns.layer().map_err(fail)?.recovery() {
                return Err(store_error(error.clone()));
            }
            if let Some(earlier) = ready {
                install(shell, "session.resume", earlier);
            }
            Ok(true)
        }
    }
}

fn notice(mut answer: Value, folder: &Path) -> String {
    if let Value::Object(fields) = &mut answer {
        fields.insert("unfinished_step_dropped".into(), Value::Bool(true));
        fields.insert("notice".into(), text("an unfinished step was dropped"));
        fields.insert("recovery_folder".into(), text(&folder.to_string_lossy()));
    }
    answer.canonical()
}

fn notice_error(shell: &mut ShellHost, recovery: Option<&Path>, error: Failure) -> Failure {
    let Some(folder) = recovery else { return error };
    shell.answer = notice(json::object([("error", text(&error.1))]), folder);
    (error.0, format!("{}; an unfinished step was dropped, recovery folder {}", error.1, folder.display()))
}

fn answer(shell: &mut ShellHost, mut value: Value, recovery: Option<PathBuf>) {
    if let Value::Object(fields) = &mut value {
        fields.insert("opening".into(), text(&shell.opening));
        if let Some(Value::Object(receipt)) = fields.get_mut("receipt") {
            receipt.insert("opening".into(), text(&shell.opening));
        }
    }
    shell.answer = if let Some(folder) = recovery {
        let result = notice(value, &folder);
        shell.lifecycle.notice = Some((folder, sha256_hex(result.as_bytes())));
        result
    } else {
        value.canonical()
    };
}

pub(super) fn route(shell: &mut ShellHost, row: &str, args: &Value) -> Result<(), Failure> {
    let outcome = route_with_outcome(shell, row, args)?;
    let mut value = outcome.receipt.to_json();
    if let Value::Object(fields) = &mut value {
        fields.insert("drafts".into(), drafts(shell));
    }
    answer(shell, value, outcome.torn_recovery);
    Ok(())
}

fn route_with_outcome(shell: &mut ShellHost, row: &str, args: &Value) -> Result<RouteOutcome, Failure> {
    shell.drain_keys()?;
    let fields = args.as_object().ok_or_else(|| fail("session arguments must be an object"))?;
    let allowed: &[&str] = match row {
        "session.resume" => &["session", "menu", "puzzle"],
        "session.new" => &["session", "menu", "puzzle", "confirm", "inventory"],
        "session.practice" => &["session", "menu", "fixture", "confirm"],
        "session.reset" => &["session", "confirm"],
        "session.undo" | "session.rollback" => &["hint", "confirm"],
        _ => return Err(fail("unknown lifecycle row")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(fail("unknown lifecycle argument"));
    }
    if !matches!(row, "session.resume" | "session.undo" | "session.rollback")
        && args.get("confirm") != Some(&Value::Bool(true))
    {
        return Err(fail("KN5:input.confirmation_required: confirm the session action"));
    }
    if matches!(row, "session.new" | "session.resume" | "session.practice") {
        nothing_unsaved(shell)?;
    }
    if shell.lifecycle.suspended.is_some() {
        match row {
            "session.practice" => return leave(shell, args),
            "session.reset" => (),
            _ => return Err(fail("leave practice with a confirmed practice action first")),
        }
    }
    if row == "session.reset" {
        let place = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no durable solve is open"))?.clone();
        let session = shell
            .turns
            .as_ref()
            .ok_or_else(|| fail("no session is open"))?
            .position()
            .revision
            .session
            .clone();
        if field(args, "session") != Some(&session) {
            return Err(fail("another session is open"));
        }
        let recovery = place.folder.join(format!("recovery-{}", id()?));
        checkpoint(&place.folder, &recovery)?;
        let answer = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?.invoke(row, args.clone());
        shell.reconcile();
        let receipt = answer.map_err(fail)?;
        match &receipt.status {
            Status::Failed(_) | Status::Refused(_) => {
                let _ = fs::remove_dir_all(&recovery);
            }
            Status::UnknownOutcome => {
                let value =
                    json::object([("receipt", receipt.to_json()), ("recovery_folder", text(path_text(&recovery)?))]);
                self::answer(shell, value, None);
                return Err(fail(format!("reset has unknown_outcome, recovery folder {}", recovery.display())));
            }
            _ => {}
        }
        return Ok(RouteOutcome { receipt: checked(receipt)?, torn_recovery: None });
    }
    if matches!(row, "session.undo" | "session.rollback") {
        let place = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no durable solve is open"))?;
        let pos = shell.turns.as_ref().ok_or_else(|| fail("no session is open"))?.position();
        let hint = args.get("hint").and_then(c600_command::ActionHint::from_json);
        let crosses = routed(shell, row, args)
            && hint.is_some_and(|h| {
                h.order == pos.order
                    && if row == "session.undo" {
                        pos.moves.undo_target == Some(h.target)
                    } else {
                        pos.moves.undo > h.target
                    }
            });
        let target = if pos.moves.undo == 1 { 1 } else { place.new_undo_target.unwrap_or(1) };
        let switch = crosses.then(|| arm(shell, target)).transpose()?;
        let receipt = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?.invoke(row, args.clone());
        shell.reconcile();
        after_key(shell, switch)?;
        return Ok(RouteOutcome { receipt: checked(receipt.map_err(fail)?)?, torn_recovery: None });
    }
    let menu = field(args, "menu")
        .map(PathBuf::from)
        .or_else(|| shell.lifecycle.active.as_ref().map(|p| p.menu.clone()))
        .ok_or_else(|| fail("a twist menu is required"))?;
    let menu = menu.canonicalize().map_err(fail)?;
    if row == "session.resume" {
        let folder = field(args, "session").ok_or_else(|| fail("a session folder is required"))?;
        return open_existing(shell, Path::new(folder), &menu);
    }
    create(shell, row, args, &menu)
}

fn report(shell: &mut ShellHost, files: Option<&Value>) -> Result<Value, Failure> {
    let drafts = drafts(shell);
    let Some(place) = &shell.lifecycle.active else {
        return Ok(json::object([
            ("session", Value::Null),
            ("root", text(path_text(&sessions_root().map_err(fail)?)?)),
        ]));
    };
    let turns = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?;
    let orbits = turns.preview_basis().map_err(fail)?.1;
    let position = turns.position();
    let inventory = place.workspace.get("inventory").ok_or_else(|| fail("missing session inventory"))?;
    let tabs = inventory
        .get("tabs")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("invalid session inventory"))?;
    let mut conflicts = Vec::new();
    for tab in tabs {
        if let Some(id) = field(tab, "id") {
            if let (Some(saved), Some(disk)) = (field(tab, "saved"), files.and_then(|files| files.get(id))) {
                if disk.as_str().is_none_or(|s| sha256_hex(s.as_bytes()) != saved) {
                    let session_text = tab.get("text").cloned().unwrap_or(Value::Null);
                    conflicts.push(json::object([
                        ("id", text(id)),
                        ("disk", disk.clone()),
                        ("session", session_text),
                    ]));
                }
            }
        }
    }
    let practice = match &shell.lifecycle.suspended {
        None => Value::Null,
        Some((source, fixture)) => {
            json::object([("session", text(path_text(&source.folder)?)), ("fixture", text(fixture))])
        }
    };
    let history = |h: c600_command::HistoryPosition| {
        let hint = |target: Option<u64>| {
            target.map_or(Value::Null, |n| {
                json::object([("order", Value::Int(position.order as i64)), ("target", Value::Int(n as i64))])
            })
        };
        json::object([
            ("cursor", Value::Int(h.undo as i64)),
            ("length", Value::Int((h.undo + h.redo) as i64)),
            ("undo", hint(h.undo_target)),
            ("redo", hint(h.redo_target)),
        ])
    };
    Ok(json::object([
        ("folder", text(path_text(&place.folder)?)),
        ("session", text(&position.revision.session)),
        ("revision", position.revision.to_json()),
        ("engine_revision", Value::Int(shell.assigned as i64)),
        ("mechanical", history(position.moves)),
        ("workspace", history(position.layout)),
        ("protection", Value::Array(orbits.into_iter().map(|o| Value::Int(o as i64)).collect())),
        ("practice", practice),
        ("inventory", inventory.clone()),
        ("conflicts", Value::Array(conflicts)),
        ("drafts", drafts),
    ]))
}

/// What a failed exit comes to: the failure that keeps the session open, or why the session goes without its log, which its
/// journal does not need. It stays with an unsaved document, whatever the exit says, and while another command is under way;
/// otherwise the solver can always leave. The exit's code decides and never its message, which can hold any text, such as a
/// file's name (K2 P3).
fn failed_exit(error: &Error, unsaved: Option<String>) -> Result<String, Failure> {
    use c600_command::code::{COMMIT_IN_FLIGHT, CONFIRMATION_REQUIRED, LANE_FULL};
    let reason = format!("{}: {}", error.code, error.detail);
    match unsaved {
        // The exit names them itself.
        Some(_) if error.code == CONFIRMATION_REQUIRED => Err(fail(reason)),
        Some(why) => Err(fail(format!("{reason}; {why}"))),
        None if [COMMIT_IN_FLIGHT, LANE_FULL].contains(&error.code) => Err(fail(reason)),
        None => Ok(reason),
    }
}

/// Product close compares the live head and both histories with a second replay
/// under the still-held lock. A session whose exit failed is still released and reports
/// `pass: false, whole: false` and the reason, but never with unsaved documents
/// ([`failed_exit`]). `log` is what the exit says about the session's log
/// ([`crate::services`]), or null when it failed.
pub(super) fn close(shell: &mut ShellHost) -> Result<Value, Failure> {
    let place = shell.lifecycle.active.clone().ok_or_else(|| fail("no solve is open"))?;
    let expected = shell.turns()?.position().clone();
    let digest = text(&expected.revision.digest);
    let sent = shell.turns()?.send("app.exit", json::object([]));
    shell.reconcile();
    let receipt = match sent.map_err(fail)? {
        Ok(Receipt { status: Status::Failed(error) | Status::Refused(error), .. }) | Err(error) => {
            let reason = failed_exit(&error, unsaved(shell))?;
            shell.finish_retirement();
            let _ = shell.sync_preview();
            closing(&mut shell.lifecycle).map_err(fail)?;
            return Ok(json::object([
                ("control", text(crate::turns::CONTROL)),
                ("form", text("journal")),
                ("pass", Value::Bool(false)),
                ("whole", Value::Bool(false)),
                ("reason", text(&reason)),
                ("log", Value::Null),
                ("live", digest),
                ("reopened", Value::Null),
                ("replayed", Value::Null),
            ]));
        }
        Ok(receipt) => checked(receipt)?,
    };
    let log = shell.results.document(&receipt.command).cloned().unwrap_or(Value::Null);
    let replay = prepare(shell, &place.folder, &place.menu, place.disk, false)?;
    let mut actual = replay.turns.position().clone();
    actual.revision.epoch = expected.revision.epoch;
    if actual != expected || place.workspace != replay.place.workspace {
        return Err(fail("the durable solve differs from the open solve"));
    }
    shell.finish_retirement();
    let _ = shell.sync_preview();
    closing(&mut shell.lifecycle).map_err(fail)?;
    Ok(json::object([
        ("control", text(crate::turns::CONTROL)),
        ("form", text("journal")),
        ("pass", Value::Bool(true)),
        ("whole", Value::Bool(true)),
        ("log", log),
        ("live", digest.clone()),
        ("reopened", digest.clone()),
        ("replayed", digest),
    ]))
}

// Inspection reports what could be decoded from the journal without opening a lock file,
// writing anything, claiming a semantic replay, opening an epoch or adopting a head.
fn inspect(folder: &Path) -> Result<Value, Failure> {
    if !folder.is_absolute() || folder.join(BUILDING).try_exists().map_err(fail)? {
        return Err(fail("inspection requires an existing session folder"));
    }
    let history = SessionDisk::read_only(folder).map_err(store_error)?.inspect().map_err(store_error)?;
    if history.genesis.profile != Profile::Solving {
        return Err(fail("the session profile is not solving"));
    }
    let records =
        history.transactions.iter().map(|t| json::object([("row", text(&t.row)), ("post", text(&t.post))])).collect();
    Ok(json::object([
        ("session", text(&history.genesis.session)),
        ("initial", text(&history.genesis.digest)),
        ("records", Value::Array(records)),
        ("damage", history.damaged.map_or(Value::Null, |e| text(&store_error(e).1))),
    ]))
}

/// UTF-8 JSON `{row, args, files?}`, `{inspect: folder}` for a read-only journal prefix,
/// or `{files?}` for the open solve. Read the response with `m6h_answer`.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_lifecycle(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let value = json::parse(utf8(request, len, "session request")?.as_bytes())
                .ok()
                .filter(|v| v.as_object().is_some())
                .ok_or_else(|| invalid("expected a session request"))?;
            let object = value.as_object().ok_or_else(|| invalid("expected a session request"))?;
            if object.contains_key("inspect") {
                let folder = field(&value, "inspect")
                    .filter(|_| object.len() == 1)
                    .ok_or_else(|| invalid("expected only a session folder to inspect"))?;
                answer(shell, inspect(Path::new(folder))?, None);
                return Ok(());
            }
            if object.keys().any(|k| !matches!(k.as_str(), "row" | "args" | "files")) {
                return Err(invalid("unknown lifecycle request field"));
            }
            if let Some(files) = value.get("files") {
                if files.as_object().is_none() {
                    return Err(invalid("files must be a JSON object"));
                }
            }
            let outcome = if let Some(row_val) = value.get("row") {
                let row = row_val
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| invalid("row must be a non-empty string"))?;
                let args = value
                    .get("args")
                    .filter(|v| v.as_object().is_some())
                    .ok_or_else(|| invalid("args must be a JSON object"))?;
                Some(route_with_outcome(shell, row, args)?)
            } else {
                if value.get("args").is_some() {
                    return Err(invalid("args requires a row"));
                }
                shell.drain_keys()?;
                None
            };
            let recovery = outcome.as_ref().and_then(|o| o.torn_recovery.clone());
            let mut result =
                report(shell, value.get("files")).map_err(|e| notice_error(shell, recovery.as_deref(), e))?;
            if let (Value::Object(fields), Some(outcome)) = (&mut result, outcome) {
                fields.insert("receipt".into(), outcome.receipt.to_json());
            }
            answer(shell, result, recovery);
            Ok(())
        })
    }
}

/// Persist a complete trusted editor snapshot `{revision, inventory}` with no path
/// access. The revision prevents an old tab update from landing after a switch.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_session_inventory(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            if len > MAX_INVENTORY_BYTES {
                return Err(invalid("session inventory exceeds size limit"));
            }
            let value = json::parse(utf8(request, len, "inventory")?.as_bytes())
                .ok()
                .filter(|v| v.as_object().is_some())
                .ok_or_else(|| invalid("invalid session snapshot"))?;
            let object = value.as_object().ok_or_else(|| invalid("invalid session snapshot"))?;
            if object.keys().any(|k| !matches!(k.as_str(), "revision" | "inventory")) {
                return Err(invalid("unknown session snapshot field"));
            }
            let turns = shell.turns()?;
            if value.get("revision") != Some(&turns.position().revision.to_json()) {
                return Err(fail("the session revision changed"));
            }
            let data = value.get("inventory").ok_or_else(|| invalid("no inventory"))?;
            let updated = workspace(turns, data.clone())?;
            let place = shell.lifecycle.active.as_mut().ok_or_else(|| fail("no durable solve is open"))?;
            save(place, updated)?;
            shell.answer = report(shell, None)?.canonical();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_command::code::{COMMIT_IN_FLIGHT, CONFIRMATION_REQUIRED, NOT_GRANTED};
    use c600_session::code::DISK_FULL;

    /// K2 P3, R2-03 and R2-07: a failed exit is told by its code. Its words can hold any other one, here as a file's name.
    #[test]
    fn a_failed_exit_is_told_by_its_code_and_never_by_its_words() {
        let end = |code: &'static str, words: &str, unsaved: bool| {
            let error = Error::new(code, format!("`docs/{words}.c600log` could not be written"));
            failed_exit(&error, unsaved.then(|| "unsaved (1)".to_owned())).map_err(|(_, reason)| reason)
        };
        let named = |code: &str, words: &str| format!("{code}: `docs/{words}.c600log` could not be written");
        // An unsaved document keeps the session open, whatever failed and however the file is called.
        for (code, words) in [(DISK_FULL, CONFIRMATION_REQUIRED), (NOT_GRANTED, DISK_FULL), (DISK_FULL, "a")] {
            let reason = named(code, words) + "; unsaved (1)";
            assert_eq!(end(code, words, true), Err(reason), "{code} `{words}`");
        }
        assert_eq!(end(CONFIRMATION_REQUIRED, "a", true), Err(named(CONFIRMATION_REQUIRED, "a")), "it says so itself");
        // Without one the solver can leave, but not while another command is under way.
        assert_eq!(end(NOT_GRANTED, "a", false), Ok(named(NOT_GRANTED, "a")));
        assert_eq!(end(COMMIT_IN_FLIGHT, DISK_FULL, false), Err(named(COMMIT_IN_FLIGHT, DISK_FULL)));
    }
}
