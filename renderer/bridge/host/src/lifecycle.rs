//! Durable solves. The diagnostics/measurement path remains m6h_open_session.
//! m6h_lifecycle takes an explicit folder and never interprets an absent name as
//! permission to create, reset or copy a fixture. A new solve may use the user root.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use c600_command::{
    CommandLayer, Error, Fate, FrameChain, FrameStamp, History, PresentedFrame, Profile, Receipt, Revision, Secret,
    Shell, ShownPreview, Status, Table,
};
use c600_digest::sha256_hex;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::command_store::{PendingOpen, SessionDisk};
use c600_session::fresh::{self, barrier, step, Own};
use c600_session::{admission, sessions_root, sync_directory, Fresh, JournalStore, NotOpen, HANDED, NOTES};

use crate::results::{Refusal, Step};
use crate::turns::{checked_menu, head_digest, Head, Opening, Puzzle, Turns};
use crate::{fixture, preload, research, utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

const INVENTORY: &str = "workspace.json";
const PREVIOUS: &str = "previous";
const UNREPORTED: &str = "unfinished-step";
const MAX_INVENTORY_BYTES: usize = 16 * 1024 * 1024;

#[cfg(windows)]
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(h_algorithm: *mut std::ffi::c_void, pb_buffer: *mut u8, cb_buffer: u32, dw_flags: u32) -> i32;
}

thread_local! {
    static WRITE_COUNT: Cell<usize> = const { Cell::new(0) };
    static FAIL_RANDOM: Cell<bool> = const { Cell::new(false) };
}

/// Test hook: fail the `fail_at`-th (1-based) host write on this thread (`0` disables faults)
/// and return how many host writes ran since the last reset.
#[doc(hidden)]
pub fn reset_write_fault(fail_at: usize) -> usize {
    fresh::watch(Some(Box::new(move |step, _| {
        // Taking back is no write of its own, and how often a rename is tried again depends on other programs.
        if matches!(step, fresh::Step::Undo | fresh::Step::Retry) {
            return Ok(());
        }
        let n = WRITE_COUNT.get() + 1;
        WRITE_COUNT.set(n);
        if n == fail_at {
            return Err(io::Error::other(format!("injected host write failure at step {n}")));
        }
        Ok(())
    })));
    WRITE_COUNT.replace(0)
}

/// Test hook: force the host's OS random source on this thread to return an error.
#[doc(hidden)]
pub fn set_random_fault(fail: bool) {
    FAIL_RANDOM.with(|f| f.set(fail));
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
        BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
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
    /// Whether this is a practice copy, also when it is opened again later.
    practice: bool,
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
    /// The copy of a torn journal, of which the caller must still be told.
    torn_recovery: Option<PathBuf>,
    /// The copy that a reset made first.
    copy: Option<PathBuf>,
    /// Folders beside a new session in which another creation has begun and not ended.
    unfinished: Vec<PathBuf>,
}

impl RouteOutcome {
    fn of(receipt: Receipt) -> RouteOutcome {
        RouteOutcome { receipt, torn_recovery: None, copy: None, unfinished: Vec::new() }
    }
}

impl Lifecycle {
    /// A size probe or an overwritten answer is not delivery. Leave the
    /// markers for the next open if the caller never read the notice. It tells of every copy that failed tries left.
    pub(super) fn delivered(&mut self, answer: &str) {
        let Some((folder, digest)) = &self.notice else { return };
        if self.active.as_ref().is_some_and(|p| folder.parent() == Some(&p.folder))
            && sha256_hex(answer.as_bytes()) == *digest
        {
            for copy in folder.parent().and_then(|solve| untold(solve).ok()).unwrap_or_default() {
                if fs::remove_file(copy.join(UNREPORTED)).is_ok() {
                    let _ = sync_directory(&copy);
                }
            }
        }
        self.notice = None;
    }

    pub(super) fn durable(&self) -> bool {
        self.active.is_some()
    }

    /// Whether the open session is one of the solver's own solves, and neither a measured run nor a practice copy.
    pub(super) fn of_the_solver(&self) -> bool {
        self.active.as_ref().is_some_and(|place| !place.practice)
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
pub(crate) fn id() -> Result<String, Failure> {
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
    for dir in folder.ancestors() {
        let copy = dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(PREVIOUS));
        if copy && fresh::there(&dir.with_file_name("journal")).map_err(fail)? {
            return Err(fail("the previous recovery copy is for inspection only"));
        }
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

/// Makes a copy in the new folder `recovery`, as a new session is made: whole and durable, or not at all. Nothing takes
/// it back afterwards, and every error names it that comes when it is there.
fn keep_copy(
    shell: &mut ShellHost,
    recovery: &Path,
    fill: impl FnOnce(&mut ShellHost, &Fresh) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let fresh = Fresh::start(recovery, research::SOLVE).map_err(fail)?;
    if let Err((code, why)) = fill(shell, &fresh) {
        return Err((code, fresh.fail(why)));
    }
    match fresh.publish(|| Ok(())) {
        Ok(_) => Ok(()),
        Err(NotOpen::Refused(why)) => Err(fail(why)),
        Err(stands) => Err(kept(shell, recovery, fail(stands))),
    }
}

// No file name supplied by an editor or a session record becomes a write grant.
// Copy just the journal, immutable objects, inventory, notes and handed-out words, never logs or earlier backups. The
// copy is `name` in the folder that `fresh` builds, or, with no name, that whole folder.
fn checkpoint(source: &Path, fresh: &Fresh, name: &str) -> Result<(), Failure> {
    let inner = |file: &str| if name.is_empty() { file.to_owned() } else { format!("{name}/{file}") };
    if !name.is_empty() {
        fresh.folder(name).map_err(fail)?;
    }
    fresh.folder(&inner("objects")).map_err(fail)?;
    for entry in fs::read_dir(source.join("objects")).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let object = entry.file_name();
        let object = object.to_str().ok_or_else(|| fail("invalid object name"))?;
        if !hex(object) {
            continue;
        }
        if !entry.file_type().map_err(fail)?.is_file() {
            return Err(fail("invalid session object"));
        }
        let bytes = fs::read(entry.path()).map_err(fail)?;
        if sha256_hex(&bytes) != object {
            continue;
        } // An unreferenced interrupted object.
        fresh.file(&inner(&format!("objects/{object}")), &bytes).map_err(fail)?;
    }
    for file in [INVENTORY, "journal"] {
        if file == "journal" || source.join(file).try_exists().map_err(fail)? {
            fresh.file(&inner(file), &fs::read(source.join(file)).map_err(fail)?).map_err(fail)?;
        }
    }
    // The notes and the words that runs handed out decide nothing: a copy without them is still the whole solve, with
    // times and origins not recorded. So they come last, and one that is missing or does not read fails no copy.
    for file in [NOTES, HANDED] {
        if let Ok(bytes) = fs::read(source.join(file)) {
            fresh.file(&inner(file), &bytes).map_err(fail)?;
        }
    }
    intact(&fresh.view(name)).map(drop)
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
    let menu = turns.pinned_menu().map_err(fail)?;
    workspace_of(&turns.position().revision, (&menu.identity, &menu.order), value)
}

fn workspace_of(r: &Revision, (set, order): (&str, &str), value: Value) -> Result<Value, Failure> {
    inventory(&value)?;
    let built = json::object([
        ("version", Value::Int(1)),
        ("session", text(&r.session)),
        ("identity", text(&r.identity)),
        ("set", text(set)),
        ("order", text(order)),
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
    let mut own = Own::default();
    let renamed = own
        .file(&tmp, bytes.as_bytes())
        .and_then(|()| step(fresh::Step::Replace, &tmp))
        .and_then(|()| fs::rename(&tmp, place.folder.join(INVENTORY)));
    renamed.map_err(|e| fail(own.fail(e)))?;
    own.keep();
    place.workspace = workspace;
    barrier(&place.folder).map_err(fail)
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

// Replay under the original lock (or read-only disk). No epoch or cut reaches disk unless Ready is accepted. That the
// folder may be a solve is the caller's to know: from the opening of `disk`, or from `admission` for one that it held.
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
            if history
                .transactions
                .get(1)
                .is_some_and(|second| second.row == "jumble.on" && second.command == "start/2")
            {
                Some(2)
            } else {
                Some(1)
            }
        }
        _ => None,
    };
    let practice = history.transactions.first().is_some_and(|t| t.row == "session.practice");
    let place =
        Place { folder: folder.into(), menu: menu.into(), disk, workspace, has_previous, new_undo_target, practice };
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

/// The copies of the solve's torn journal of which nobody was told yet, the newest last.
fn untold(folder: &Path) -> Result<Vec<PathBuf>, Failure> {
    let live = fs::read(folder.join("journal")).map_err(fail)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let copy = entry.path();
        if !entry.file_name().to_str().and_then(|s| s.strip_prefix("recovery-")).is_some_and(hex)
            || !entry.file_type().map_err(fail)?.is_dir()
            || !fresh::there(&copy.join(UNREPORTED)).map_err(fail)?
            || fresh::is_unfinished(&copy).map_err(fail)?
        {
            continue;
        }
        let bytes = read_optional(&copy.join("journal"))?.unwrap_or_default();
        let scan = c600_session::journal::scan(&bytes);
        if scan.tail == c600_session::journal::Tail::Torn && live.starts_with(&bytes[..scan.end as usize]) {
            let made = fs::metadata(copy.join(UNREPORTED)).and_then(|marker| marker.modified()).map_err(fail)?;
            found.push((made, copy));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, copy)| copy).collect())
}

fn open_existing(shell: &mut ShellHost, folder: &Path, menu: &Path) -> Result<RouteOutcome, Failure> {
    if shell.turns.is_some() && shell.lifecycle.active.is_none() {
        return Err(fail("a measured run cannot switch solves"));
    }
    let resolved_folder = resolved(folder)?;
    let folder = resolved_folder.as_path();
    writable_solve(folder)?;
    let disk = research::existing(folder).map_err(store_error)?;
    let ready = prepare(shell, folder, menu, disk, true)?;
    let torn_recovery = match &ready.torn_journal {
        // Before the cut a copy of the journal as it is now is whole and durable, whatever earlier tries left.
        Some(raw_bytes) => {
            let recovery = folder.join(format!("recovery-{}", id()?));
            keep_copy(shell, &recovery, |_, fresh| {
                fresh.file("journal", raw_bytes).and_then(|()| fresh.file(UNREPORTED, &[])).map_err(fail)
            })?;
            Some(recovery)
        }
        // A process can die after the cut and before delivering the answer.
        None => untold(folder)?.pop(),
    };
    let mut cut = false;
    if let Err(e) = ready.pending.clone().accept_with_cut(ready.turns.position().revision.epoch, &mut cut) {
        let error = store_error(e);
        return Err(match &torn_recovery {
            Some(recovery) if !cut && ready.torn_journal.is_some() => kept(shell, recovery, error),
            recovery => notice_error(shell, recovery.as_deref(), error),
        });
    }
    let receipt = install(shell, "session.resume", ready);
    Ok(RouteOutcome { torn_recovery, ..RouteOutcome::of(receipt) })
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
fn practice(
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    fixture: &fixture::Fixture,
) -> Result<(), Failure> {
    if fixture.puzzle == Puzzle::JumbleOn {
        let revision = layer.revision().to_json();
        press(shell, layer, "jumble.on", json::object([("revision", revision)]))?;
    }
    for committed in &fixture.committed {
        let Value::Object(mut args) = committed.clone() else {
            return Err(fail("invalid fixture press"));
        };
        if args.contains_key("revision") {
            args.insert("revision".into(), layer.revision().to_json());
        }
        let row = if let Some(letters) = args.get("letters").cloned() {
            // The word commits only as the preview it names (K2 P4, rule 2).
            let preview = rebuild_word(shell, layer, letters)?;
            args.insert("preview".into(), Value::Int(preview as i64));
            "jumble.word.commit"
        } else {
            fixture.puzzle.twist_row()
        };
        press(shell, layer, row, Value::Object(args))?;
    }
    if head_digest(layer) != fixture.digest || !layer.protected().orbits().is_empty() {
        return Err(fail("the practice head or protection differs from its fixture"));
    }
    Ok(())
}

/// Prepares a word commit of a session that is rebuilt from its fixture, before any display shows it: the word's
/// preview, and the frame of the rebuild, which comes before every frame of a device. The preview's number.
///
/// This is the one place in the program where no real frame stands behind a commit. It may be so because no solver
/// decides here: `session.practice` replays the letters of a fixture file, in the file's order, into a new practice
/// session that no window shows yet, and the session opens only if it reaches the digest that the file names. The
/// words of a solve never come this way.
fn rebuild_word(shell: &mut Shell, layer: &mut CommandLayer<JournalStore>, letters: Value) -> Result<u64, Failure> {
    let draft = json::object([("draft", json::object([("letters", letters)]))]);
    let receipt = shell.invoke(layer, "operation.preview", draft).map_err(store_error)?;
    layer.run_jobs();
    let ended = layer.outcome(&receipt.command, &receipt.request).unwrap_or(receipt);
    let job = checked(ended)?.job;
    let pending = layer.pending_preview().filter(|preview| Some(preview.id) == job);
    let shown = ShownPreview::of(pending.ok_or_else(|| fail("the word's preview is not pending"))?);
    let id = shown.id;
    let stamp = FrameStamp { device_epoch: 0, surface: 0, surface_generation: 0, sequence: id };
    let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
    shell.present(layer, id, &frame).map_err(store_error)?;
    Ok(id)
}

fn press(
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    row: &str,
    args: Value,
) -> Result<Receipt, Failure> {
    checked(shell.invoke(layer, row, args).map_err(store_error)?)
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
    // The place is looked at and the folder beside it made before anything slow.
    let fresh = Fresh::start(&folder, research::SOLVE).map_err(fail)?;
    let unfinished = fresh.beside().to_vec();
    let filled = match fill(shell, row, args, menu, (&session, puzzle), &source, &fresh) {
        Ok(filled) => filled,
        Err((code, why)) => return Err((code, fresh.fail(why))),
    };
    let built = fresh.publish(|| Ok(())).map_err(fail)?;
    // The new solve exists from here on. Until it is open the earlier one stays the active one.
    if row == "session.new" {
        if let Some(from) = &source {
            shell.lifecycle.origins.insert(
                folder.clone(),
                Origin { folder: from.folder.clone(), menu: from.menu.clone(), epochs: Vec::new() },
            );
        }
    }
    let disk = built.open().map_err(fail)?;
    let opened = prepare(shell, &folder, menu, disk, false).and_then(|ready| {
        if ready.turns.puzzle() != filled.puzzle || ready.head.digest() != filled.digest {
            return Err(fail("it does not open as it was made"));
        }
        ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
        Ok(ready)
    });
    let mut ready = opened.map_err(|(code, why)| (code, built.not_open(why).to_string()))?;
    ready.receipt = filled.receipt;
    if let (Some(place), "session.practice") = (source, row) {
        shell.lifecycle.suspended = Some((place, filled.digest));
    }
    let receipt = install(shell, row, ready);
    Ok(RouteOutcome { unfinished, ..RouteOutcome::of(receipt) })
}

/// What a new session was made as.
struct Filled {
    receipt: Receipt,
    puzzle: Puzzle,
    digest: String,
}

/// Makes everything of the new session `session` in `fresh`; its layer and disk are gone again at the end.
fn fill(
    shell: &mut ShellHost,
    row: &str,
    args: &Value,
    menu: &Path,
    (session, mut puzzle): (&str, Puzzle),
    source: &Option<Place>,
    fresh: &Fresh,
) -> Result<Filled, Failure> {
    let fixture = if row == "session.practice" {
        if source.is_none() {
            return Err(fail("practice requires an open solve"));
        }
        let path = field(args, "fixture").ok_or_else(|| fail("a practice fixture is required"))?;
        let fixture = fixture::read(Path::new(path)).map_err(fail)?;
        let parent = Path::new(path).parent().ok_or_else(|| fail("a practice fixture needs a parent folder"))?;
        let directory = parent.join(fixture::SESSION);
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
        puzzle = fixture.puzzle;
        Some(fixture)
    } else {
        None
    };
    // Checked before the journal is made, so that a first `jumble.on` is made with the very menu that was checked.
    let exact = load_exact(shell)?;
    let first_menu = checked_menu(exact.clone(), menu, &shell.gate()?).map_err(fail)?;
    let pins = (first_menu.identity.clone(), first_menu.order.clone());
    let start = action(session, fixture.as_ref().map(|f| f.digest.as_str()));
    if source.is_some() {
        invoke(shell, row, start.clone())?;
    }

    let store = JournalStore::fresh(fresh).map_err(store_error)?;
    let launch = secret(&fresh.path()).map_err(fail)?;
    let mut layer = Box::new(CommandLayer::new(
        shell.kernel.clone(),
        Table::h08(),
        launch.clone(),
        store,
        session,
        shell.kernel.solved(),
        ProtectedSet::none(),
    ));
    if let Some(e) = layer.recovery() {
        return Err(store_error(e.clone()));
    }
    if row == "session.new" {
        match source {
            Some(from) => checkpoint(&from.folder, fresh, PREVIOUS)?,
            None => {
                checkpoint(&fresh.path(), fresh, "start")?;
                fresh.file("start/lock", &[]).map_err(fail)?;
            }
        }
    }
    // One shell for all of it: two on one secret would mint the same tokens.
    let mut trusted = Shell::new(launch, "start");
    let receipt = press(&mut trusted, &mut layer, row, start)?;
    layer.pin_menu(exact, first_menu).map_err(store_error)?;
    if let Some(fixture) = &fixture {
        practice(&mut trusted, &mut layer, fixture)?;
    } else if puzzle == Puzzle::JumbleOn {
        let revision = layer.revision().to_json();
        press(&mut trusted, &mut layer, "jumble.on", json::object([("revision", revision)]))?;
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
    let workspace = workspace_of(layer.revision(), (&pins.0, &pins.1), initial)?;
    fresh.file(INVENTORY, workspace.canonical().as_bytes()).map_err(fail)?;
    // The fixture's steps are no actions of the solver, so a practice copy begins without notes.
    if fixture.is_none() {
        fresh.file(NOTES, &layer.store().held_notes()).map_err(fail)?;
    }
    let digest = head_digest(&layer);
    drop(layer);
    intact(&fresh.view(""))?;
    Ok(Filled { receipt, puzzle, digest })
}

fn leave(shell: &mut ShellHost, args: &Value) -> Result<RouteOutcome, Failure> {
    let (source, fixture) = shell.lifecycle.suspended.clone().ok_or_else(|| fail("no practice is open"))?;
    if field(args, "session") != Some(path_text(&source.folder)?) || field(args, "fixture") != Some(&fixture) {
        return Err(fail("the practice return does not name its solve and fixture"));
    }
    admission::solve(&source.folder).map_err(store_error)?;
    let mut ready = prepare(shell, &source.folder, &source.menu, source.disk, false)?;
    let press = action(&ready.turns.position().revision.session, Some(&fixture));
    ready.receipt = invoke(shell, "session.practice", press)?;
    ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
    shell.lifecycle.suspended = None;
    Ok(RouteOutcome::of(install(shell, "session.practice", ready)))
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
    if !fresh::there(&backup.join("journal")).map_err(fail)? || fresh::is_unfinished(&backup).map_err(fail)? {
        return Err(fail("the recovery point for the earlier solve is missing or unfinished"));
    }
    let origin = shell
        .lifecycle
        .origins
        .get(&place.folder)
        .cloned()
        .ok_or_else(|| fail("cannot undo the new session after a restart; reopen the earlier solve directly"))?;
    if !origin.folder.is_dir() {
        return Err(fail("the earlier session folder is missing"));
    }
    let folder = resolved(&origin.folder)?;
    writable_solve(&folder)?;
    if folder != origin.folder {
        return Err(fail("the earlier session folder changed"));
    }
    let disk = research::existing(&folder).map_err(store_error)?;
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

/// `text` is whether the key was pressed in a text field, which keeps its undo.
pub(super) fn before_key(
    shell: &mut ShellHost,
    key: &str,
    repeat: bool,
    text: bool,
) -> Result<Option<Switch>, Failure> {
    if repeat || text || !may_restore(shell, key) {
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
    let answer = json::object([("error", text(&error.1)), ("opening", text(&shell.opening))]);
    shell.answer = notice(answer, folder);
    (error.0, format!("{}; an unfinished step was dropped, recovery folder {}", error.1, folder.display()))
}

/// The error of an action after its copy was made: it names the copy.
fn kept(shell: &mut ShellHost, copy: &Path, error: Failure) -> Failure {
    let folder = copy.to_string_lossy();
    let opening = text(&shell.opening);
    let answer = [("error", text(&error.1)), ("opening", opening), ("recovery_folder", text(&folder))];
    shell.answer = json::object(answer).canonical();
    (error.0, format!("{}; recovery folder {folder}", error.1))
}

fn answer(shell: &mut ShellHost, mut value: Value, outcome: Option<RouteOutcome>) {
    if let Value::Object(fields) = &mut value {
        fields.insert("opening".into(), text(&shell.opening));
        if let Some(Value::Object(receipt)) = fields.get_mut("receipt") {
            receipt.insert("opening".into(), text(&shell.opening));
        }
    }
    let Some(outcome) = outcome else {
        shell.answer = value.canonical();
        return;
    };
    let name = |folder: &PathBuf| text(&folder.to_string_lossy());
    if let Value::Object(fields) = &mut value {
        if let Some(copy) = &outcome.copy {
            fields.insert("recovery_folder".into(), name(copy));
        }
        if !outcome.unfinished.is_empty() {
            fields.insert("unfinished_folders".into(), Value::Array(outcome.unfinished.iter().map(name).collect()));
        }
    }
    shell.answer = if let Some(folder) = outcome.torn_recovery {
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
    answer(shell, value, Some(outcome));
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
        let session =
            shell.turns.as_ref().ok_or_else(|| fail("no session is open"))?.position().revision.session.clone();
        if field(args, "session") != Some(&session) {
            return Err(fail("another session is open"));
        }
        let recovery = place.folder.join(format!("recovery-{}", id()?));
        keep_copy(shell, &recovery, |shell, fresh| {
            checkpoint(&place.folder, fresh, "")?;
            // A copy that the ordinary opener would refuse, or would open as another solve, is no copy.
            let copy = prepare(shell, &fresh.path(), &place.menu, fresh.view(""), false)?;
            if copy.place.workspace != place.workspace {
                return Err(fail("the session inventory changed since the solve was opened"));
            }
            Ok(())
        })?;
        let answer = match shell.turns.as_mut() {
            Some(turns) => turns.invoke(row, args.clone()).map_err(fail),
            None => Err(fail("no session is open")),
        };
        shell.reconcile();
        let receipt = answer.map_err(|error| kept(shell, &recovery, error))?;
        if matches!(receipt.status, Status::UnknownOutcome) {
            let folder = text(&recovery.to_string_lossy());
            self::answer(shell, json::object([("receipt", receipt.to_json()), ("recovery_folder", folder)]), None);
            return Err(fail(format!("reset has unknown_outcome, recovery folder {}", recovery.display())));
        }
        let receipt = checked(receipt).map_err(|error| kept(shell, &recovery, error))?;
        return Ok(RouteOutcome { copy: Some(recovery), ..RouteOutcome::of(receipt) });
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
        return Ok(RouteOutcome::of(checked(receipt.map_err(fail)?)?));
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
    let tabs = inventory.get("tabs").and_then(Value::as_array).ok_or_else(|| fail("invalid session inventory"))?;
    let mut conflicts = Vec::new();
    for tab in tabs {
        if let Some(id) = field(tab, "id") {
            if let (Some(saved), Some(disk)) = (field(tab, "saved"), files.and_then(|files| files.get(id))) {
                if disk.as_str().is_none_or(|s| sha256_hex(s.as_bytes()) != saved) {
                    let session_text = tab.get("text").cloned().unwrap_or(Value::Null);
                    conflicts.push(json::object([("id", text(id)), ("disk", disk.clone()), ("session", session_text)]));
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
    admission::solve(&place.folder).map_err(store_error)?;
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
    if !folder.is_absolute() {
        return Err(fail("inspection requires an existing session folder"));
    }
    let disk = SessionDisk::read_only(folder).map_err(store_error)?;
    let history = disk.inspect().map_err(store_error)?;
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
            let mut result = report(shell, value.get("files")).map_err(|e| match &outcome {
                Some(RouteOutcome { copy: Some(copy), .. }) => kept(shell, copy, e),
                Some(outcome) => notice_error(shell, outcome.torn_recovery.as_deref(), e),
                None => e,
            })?;
            if let (Value::Object(fields), Some(outcome)) = (&mut result, &outcome) {
                fields.insert("receipt".into(), outcome.receipt.to_json());
            }
            answer(shell, result, outcome);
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
