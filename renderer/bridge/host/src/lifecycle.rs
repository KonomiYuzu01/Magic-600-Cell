//! Durable solves. The diagnostics/measurement path remains m6h_open_session.
//! m6h_lifecycle takes an explicit folder and never interprets an absent name as
//! permission to create, reset or copy a fixture. A new solve may use the user root.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use c600_command::layer::frame::{self, Frame};
use c600_command::layer::roles::Roles;
use c600_command::layer::{next, plan};
use c600_command::solving::{self, CarriedDraft};
use c600_command::{
    code, things::Things, CarriedLayer, CommandLayer, Error, Fate, FrameChain, FrameStamp, PresentedFrame, Profile,
    Receipt, Secret, Shell, ShownPreview, SlotMap, Status, Table, WayHere, GRIP_REBIND_ROW,
};
use c600_digest::sha256_hex;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::{ProtectedSet, ProtectionMode, Snapshot};
use c600_overlay::{Overlay as File, Record};
use c600_session::command_store::{PendingOpen, Reading, SessionDisk, Whole};
use c600_session::fresh::{self, barrier, step, Built, Own};
use c600_session::{admission, sessions_root, sync_directory, Fresh, JournalStore, NotOpen, HANDED, NOTES};

use crate::evidence::Held;
use crate::lessons::start::{self, Begin};
use crate::overlay::practice::{Carried, Theirs};
use crate::programs::Whose;
use crate::results::{JobRow, Refusal, Step};
use crate::turns::{checked_menu, head_digest, Head, Opening, Puzzle, Turns};
use crate::{fixture, overlay, research, utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

mod bring_back;
pub mod import;
mod last;
mod openings;
mod rescue;
mod things;
pub(crate) use bring_back::bring_back;
pub(crate) use import::Imports;
use openings::Ground;
pub(crate) use openings::Openings;
pub use openings::{OpeningStep, Watch};
use rescue::Rescue;
pub(crate) use rescue::{looked, told, Stamp};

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
    /// The number of the opening whose solve is being taken over, until the new session's receipt has it.
    taking: Option<u64>,
    /// The texts of the practice copy that is being taken over, until its session begins.
    texts: Option<Record>,
    notice: Option<(PathBuf, String)>,
    /// The unsaved texts that the solver agreed to lose with the switch that is asked for now, as an exit expects them. They
    /// go in [`install`], behind every write that can still refuse the switch, and with no other call than this one.
    gives_up: Option<Value>,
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
    /// In a new solve: how many actions its start made in the history of the moves: `session.new`, and `jumble.on` with
    /// `puzzle: "jumble-on"`. One undo at the last of them goes back over both. A slot map that the solve took along stands
    /// in the history of the desk.
    new_start: Option<u64>,
    /// In a practice copy, also when it is opened again later: how many actions it was made with. Practice begins behind
    /// them, and nothing goes back past that ([`past_the_start`]).
    practice: Option<u64>,
}

impl Place {
    fn undoes_start(&self, target: u64) -> bool {
        (self.has_previous && target == 1) || (self.longer_start() && self.new_start == Some(target))
    }

    /// Whether the start made more than the one action that every new solve begins with.
    fn longer_start(&self) -> bool {
        self.new_start.is_some_and(|start| start > 1)
    }
}

/// A replayed solve that no one has taken over yet. It is handed on in a box: each function on the way would otherwise keep
/// copies of all of it on a stack, in a build without optimisation, and the first thread's is 1 MiB.
struct Ready {
    place: Place,
    turns: Turns,
    head: Head,
    receipt: Receipt,
    pending: PendingOpen,
    torn_journal: Option<Vec<u8>>,
    /// [`seen`] before the replay.
    seen: [Option<String>; 2],
    /// [`untold`], when a worker looked.
    untold: Option<Vec<PathBuf>>,
    /// The customisations that a practice copy has of its own, and the record of its texts.
    theirs: Option<Theirs>,
    texts: Option<Record>,
}

/// The digests of the files beside the journal that an opening reads and that can change: one in the solve's folder, whose
/// other files have their digest for a name, and the twist menu's. Neither grows with the solve. What tells the journal is
/// with its opening ([`PendingOpen::still`]).
fn seen(folder: &Path, menu: &Path) -> [Option<String>; 2] {
    let files = [folder.join(INVENTORY), menu.to_path_buf()];
    files.map(|file| fs::read(file).ok().map(|bytes| sha256_hex(&bytes)))
}

impl Ready {
    /// The solve was replayed beside its place, which it has now: it goes on there, in `folder`, with the lock that `disk`
    /// holds.
    fn goes_on_in(&mut self, folder: &Path, disk: SessionDisk) {
        self.place.disk.goes_on_in(disk);
        self.place.folder = folder.to_owned();
        self.theirs.iter_mut().for_each(|theirs| theirs.goes_on_in(folder));
        self.texts = self.texts.take().map(|texts| texts.goes_on_in(folder));
    }

    /// The last look of the worker that replayed the solve, at everything that is as long as the solve. What it finds, the
    /// taking over need not look for ([`PendingOpen::look`]).
    fn look(&mut self) -> Result<(), Failure> {
        self.pending.look().map_err(store_error)?;
        self.untold = untold(&self.place.folder).ok();
        Ok(())
    }

    /// What a replay beside the open solve leaves for the moment that it is taken over ([`Turns::settle_in`]). The files
    /// must still hold what was replayed; the solve's lock kept every program away that asks for one.
    fn settle(&mut self, shell: &ShellHost) -> Result<(), Failure> {
        self.pending.still().map_err(store_error)?;
        if seen(&self.place.folder, &self.place.menu) != self.seen {
            return Err(fail("the solve or its twist menu changed while it was being opened"));
        }
        let overlay = shell.overlay.as_ref().ok_or_else(|| fail("the customisation overlay is not installed"))?;
        let copy = self.place.practice.is_some();
        self.turns.settle_in(&self.place.folder, overlay, self.theirs.as_ref(), copy).map_err(fail)
    }
}

/// What a replay gives: the solve, and, when it is a new one, the folder that it was made in.
struct Replayed {
    ready: Box<Ready>,
    made: Option<Made>,
    /// The solve of a backup, in the folder that it was brought back in.
    back: Option<bring_back::Back>,
}

/// A new solve, which is taken back when it is dropped beside its place.
struct Made {
    at: At,
    /// Its place.
    folder: PathBuf,
    session: String,
    /// Whether it is opened once it has its place, or stands beside the open solve.
    opens: bool,
    digest: String,
    /// What the open solve must still be told of it.
    start: Option<Value>,
    /// The open solve's answer to that.
    receipt: Option<Receipt>,
    /// What a practice copy took along of the solver's things, for the answer.
    things: Option<Value>,
    /// What stays of the damaged solve that it is made of, for the answer.
    rescued: Option<Value>,
    unfinished: Vec<PathBuf>,
    /// What was sent to it so far, for the record of the run, until that is told of its place.
    held: Option<Held>,
}

/// How far a new solve is.
enum At {
    /// In a folder beside its place.
    Beside(Fresh),
    /// In its place.
    Stands(Built),
    /// There, and open under its lock.
    Open(Built),
    /// A step between two of these failed.
    Nowhere,
}

impl Made {
    /// Gives the solve its place, if it has none yet and `decide` agrees right before. It exists from here on.
    fn publish(&mut self, decide: &dyn Fn() -> bool) -> Result<(), Failure> {
        let fresh = match std::mem::replace(&mut self.at, At::Nowhere) {
            At::Beside(fresh) => fresh,
            at => {
                self.at = at;
                return Ok(());
            }
        };
        let decide = || if decide() { Ok(()) } else { Err(io::Error::from(io::ErrorKind::Interrupted)) };
        self.at = At::Stands(fresh.publish(decide).map_err(fail)?);
        Ok(())
    }

    /// Opens the solve that has its place, under its lock, as `ready`, if it is not open yet. It reads every file of it.
    fn open(&mut self, ready: &mut Ready) -> Result<(), Failure> {
        let built = match std::mem::replace(&mut self.at, At::Nowhere) {
            At::Stands(built) => built,
            at => {
                self.at = at;
                return Ok(());
            }
        };
        ready.goes_on_in(&self.folder, built.open().map_err(fail)?);
        self.at = At::Open(built);
        Ok(())
    }

    /// Why the solve that stands is not open, in the words of `why`.
    fn not_open(&self, why: String) -> String {
        match &self.at {
            At::Stands(built) | At::Open(built) => built.not_open(why).to_string(),
            At::Beside(_) | At::Nowhere => why,
        }
    }

    /// The record of the run is told that the solve stands, on the window's thread.
    fn told(&mut self) {
        if let Some(held) = self.held.take() {
            held.stand(&self.folder);
        }
    }

    /// It stands beside the open solve, which stays open: another window may open it.
    fn stands_beside(self) -> Stood {
        let fields = [
            ("folder", text(&self.folder.to_string_lossy())),
            ("session", text(&self.session)),
            ("fixture", text(&self.digest)),
        ];
        let Made { folder, receipt, things, unfinished, held, .. } = self;
        Stood { unfinished, made: json::object(fields), receipt, things, held: held.map(|held| (folder, held)) }
    }
}

/// A new solve that has its place beside the open one, as the window is told of it.
struct Stood {
    unfinished: Vec<PathBuf>,
    made: Value,
    /// The answer of the row that made it, if the open solve was told of it.
    receipt: Option<Receipt>,
    things: Option<Value>,
    held: Option<(PathBuf, Held)>,
}

impl Stood {
    /// [`Made::told`].
    fn told(&mut self) {
        if let Some((folder, held)) = self.held.take() {
            held.stand(&folder);
        }
    }

    /// What the call answers that took it over, as the opening `job` if it was one.
    fn outcome(&self, job: u64) -> RouteOutcome {
        let of_the_opening = || {
            let (command, request) = (format!("opening/{job}"), String::new());
            Receipt { command, request, job: Some(job), status: Status::Accepted }
        };
        let (unfinished, made) = (self.unfinished.clone(), Some(self.made.clone()));
        let receipt = self.receipt.clone().unwrap_or_else(of_the_opening);
        RouteOutcome { unfinished, made, things: self.things.clone(), ..RouteOutcome::of(receipt) }
    }
}

struct RouteOutcome {
    receipt: Receipt,
    /// The copy of a torn journal, of which the caller must still be told.
    torn_recovery: Option<PathBuf>,
    /// The copy that a reset made first.
    copy: Option<PathBuf>,
    /// Folders beside a new session in which another creation has begun and not ended.
    unfinished: Vec<PathBuf>,
    /// The practice copy that was made beside the open solve, which stays open.
    made: Option<Value>,
    /// What stays of the damaged solve that this one was made of.
    rescued: Option<Value>,
    /// What a practice copy took along of the solver's things, and what stayed.
    things: Option<Value>,
}

impl RouteOutcome {
    fn of(receipt: Receipt) -> RouteOutcome {
        let (unfinished, made) = (Vec::new(), None);
        RouteOutcome { receipt, torn_recovery: None, copy: None, unfinished, made, rescued: None, things: None }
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

    /// The folder of the open solve and its workspace as it was saved last.
    pub(super) fn stands(&self) -> Option<(&Path, &Value)> {
        self.active.as_ref().map(|place| (place.folder.as_path(), &place.workspace))
    }

    pub(super) fn durable(&self) -> bool {
        self.active.is_some()
    }

    /// Where the session that opens now has its texts.
    pub(super) fn whose(&mut self) -> Whose {
        match &self.active {
            None => Whose::Run,
            Some(Place { practice: None, .. }) => Whose::Account,
            Some(_) => Whose::Copy(self.texts.take()),
        }
    }

    /// Whether a solve of the solver's own is open: neither a practice copy nor a measured run.
    pub(super) fn of_the_solver(&self) -> bool {
        self.active.as_ref().is_some_and(|place| place.practice.is_none())
    }

    /// In a practice copy: how many actions it was made with.
    pub(super) fn practice(&self) -> Option<u64> {
        self.active.as_ref().and_then(|place| place.practice)
    }

    pub(super) fn describe_opening(&mut self, step: &mut Step) {
        if let Some((row, receipt)) = self.opening.take() {
            step.row = Some(row);
            step.command = Some(receipt.command);
            step.request = Some(receipt.request);
            step.status = Some(receipt.status.name());
            step.job = self.taking.take();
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

/// The folder of the open solve, where it has one.
pub(crate) fn folder(state: &Lifecycle) -> Option<&Path> {
    state.active.as_ref().map(|place| place.folder.as_path())
}

pub fn closing(state: &mut Lifecycle) -> Result<(), Refusal> {
    state.active = None;
    state.suspended = None;
    Ok(())
}

fn fail(reason: impl ToString) -> Failure {
    (M6H_E_SESSION, reason.to_string())
}
/// An error of a file or a folder. A full disk is told by the code that the store gives it.
fn storage(error: io::Error) -> Failure {
    fail(fresh::said(&error))
}
/// The refusal of a row's arguments, with the code that the command layer has for them. The window leaves codes out.
fn form(reason: &str) -> Failure {
    fail(format!("{}: {reason}", code::ARGUMENT_FORM))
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
pub(crate) fn resolved(path: &Path) -> Result<PathBuf, Failure> {
    if !path.is_absolute() {
        return Err(form("use an absolute session folder"));
    }
    ordinary(path.canonicalize().map_err(storage)?)
}

/// `folder`, which has no links, with an ordinary drive path in the spelling that it has at the C boundary.
fn ordinary(folder: PathBuf) -> Result<PathBuf, Failure> {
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
        if copy && fresh::there(&dir.with_file_name("journal")).map_err(storage)? {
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
    let fresh = Fresh::start(recovery, research::SOLVE).map_err(storage)?;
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
        fresh.folder(name).map_err(storage)?;
    }
    copied_objects(source, fresh, &inner("objects"))?;
    for file in [INVENTORY, "journal"] {
        if file == "journal" || source.join(file).try_exists().map_err(storage)? {
            fresh.file(&inner(file), &fs::read(source.join(file)).map_err(storage)?).map_err(storage)?;
        }
    }
    // The notes, the words that runs handed out and the import that a solve came from decide nothing: a copy without them
    // is still the whole solve, with times and origins not recorded. So they come last, and one that is missing or does
    // not read fails no copy.
    for file in [NOTES, HANDED, import::POINTER] {
        if let Ok(bytes) = fs::read(source.join(file)) {
            fresh.file(&inner(file), &bytes).map_err(storage)?;
        }
    }
    intact(&fresh.view(name), None, false).map(drop)
}

/// Copies the objects of the solve `source` whose bytes are what their names say into the new folder `objects`.
fn copied_objects(source: &Path, fresh: &Fresh, objects: &str) -> Result<(), Failure> {
    fresh.folder(objects).map_err(storage)?;
    for entry in fs::read_dir(source.join("objects")).map_err(storage)? {
        let entry = entry.map_err(storage)?;
        let object = entry.file_name();
        let object = object.to_str().ok_or_else(|| fail("invalid object name"))?;
        if !hex(object) {
            continue;
        }
        if !entry.file_type().map_err(storage)?.is_file() {
            return Err(fail("invalid session object"));
        }
        let bytes = fs::read(entry.path()).map_err(storage)?;
        if sha256_hex(&bytes) != object {
            continue;
        } // An unreferenced interrupted object.
        fresh.file(&format!("{objects}/{object}"), &bytes).map_err(storage)?;
    }
    Ok(())
}

/// The solve that `disk` holds, read once; a journal whose end is torn only where `torn` allows it. A damaged one is refused
/// with the steps that are whole, and where the solve `at` was to be opened, the window's next look at it has them from here.
fn intact(disk: &SessionDisk, at: Option<&Path>, torn: bool) -> Result<Reading, Failure> {
    let stamp = at.and_then(Stamp::of);
    let read = disk.read_once(torn).map_err(store_error)?;
    if let Some(e) = read.damaged() {
        let whole = read.whole().map_err(store_error)?;
        looked(stamp, whole.as_ref());
        let whole = whole.map_or_else(String::new, |whole| format!(". {}", whole.says()));
        return Err(fail(format!("{}: {}{whole}", e.code, e.detail)));
    }
    // A damage that only the replay finds leaves no whole steps to ask about.
    looked(stamp, None);
    if read.genesis().profile != Profile::Solving {
        return Err(fail("the session profile is not solving"));
    }
    Ok(read)
}

/// What an opening compares or looks up in the journal that it replays.
struct Recorded {
    session: String,
    /// How many actions there are, and the digest of the state after them.
    count: u64,
    end: String,
    first: Option<String>,
    /// How many actions the start of the solve made, and how many of them stand in the history of the moves.
    start: u64,
    moves: u64,
    /// The twist menus that the rotations name, by set and order.
    menus: BTreeSet<(Option<String>, Option<String>)>,
}

impl Recorded {
    fn of(read: &Reading) -> Recorded {
        let actions = read.transactions();
        let start = || actions.iter().take_while(|t| t.command.starts_with("start/"));
        let mut menus = BTreeSet::new();
        for rotation in actions.iter().flat_map(|t| t.rotation.iter().chain(&t.rotations)) {
            if let Some(Value::Object(pin)) = rotation.get("binding").and_then(|b| b.get("menu")) {
                let part = |key: &str| pin.get(key).and_then(Value::as_str).map(str::to_owned);
                menus.insert((part("set"), part("order")));
            }
        }
        Recorded {
            session: read.genesis().session.clone(),
            count: actions.len() as u64,
            end: actions.last().map_or(&read.genesis().digest, |t| &t.post).clone(),
            first: actions.get(0).map(|t| t.row.clone()),
            start: start().count() as u64,
            moves: start().filter(|t| t.row != GRIP_REBIND_ROW).count() as u64,
            menus,
        }
    }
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
    let revision = &turns.position().revision;
    workspace_of((&revision.session, &revision.identity), (&menu.identity, &menu.order), value)
}

/// The inventory `value` as the file of the solve that has this session, model and twist menu.
fn workspace_of((session, identity): (&str, &str), (set, order): (&str, &str), value: Value) -> Result<Value, Failure> {
    inventory(&value)?;
    let built = json::object([
        ("version", Value::Int(1)),
        ("session", text(session)),
        ("identity", text(identity)),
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
    renamed.map_err(|e| fail(own.fail(fresh::said(&e))))?;
    own.keep();
    place.workspace = workspace;
    barrier(&place.folder).map_err(storage)
}

fn load_workspace(folder: &Path, turns: &mut Turns) -> Result<Value, Failure> {
    let path = folder.join(INVENTORY);
    if !path.try_exists().map_err(storage)? {
        return workspace(turns, empty_inventory());
    }
    let meta = path.symlink_metadata().map_err(storage)?;
    if !meta.is_file() {
        return Err(fail("invalid inventory file"));
    }
    if meta.len() > MAX_INVENTORY_BYTES as u64 {
        return Err(fail("session inventory exceeds size limit"));
    }
    let stored = json::parse(&fs::read(path).map_err(storage)?).map_err(|_| fail("damaged session inventory"))?;
    let value = stored.get("inventory").ok_or_else(|| fail("unknown inventory format"))?;
    if workspace(turns, value.clone())? != stored {
        return Err(fail("foreign or newer inventory, model or twist menu"));
    }
    Ok(stored)
}

/// `work` over what a replay reads of the host, on this thread.
fn grounded<T>(shell: &mut ShellHost, work: impl FnOnce(&mut Ground) -> T) -> T {
    let mut ground = Ground::of(shell);
    let made = work(&mut ground);
    ground.back(shell);
    made
}

// Replay under the original lock (or read-only disk). No epoch or cut reaches disk unless Ready is accepted. That the
// folder may be a solve is the caller's to know: from the opening of `disk`, or from `admission` for one that it held.
// It has the built-in keys and no documents until `Ready::settle`.
fn prepare(
    ground: &mut Ground,
    folder: &Path,
    menu: &Path,
    disk: SessionDisk,
    allow_torn: bool,
) -> Result<Box<Ready>, Failure> {
    let seen = seen(folder, menu);
    let read = intact(&disk, Some(folder), allow_torn)?;
    let recorded = Recorded::of(&read);
    if recorded.session.is_empty() {
        return Err(fail("missing session identity"));
    }
    let gate = ground.gate()?;
    let exact = ground.exact()?;
    let torn_journal = read.torn().map(<[u8]>::to_vec);
    let pending = read.prepare();
    let mut turns = Turns::resume_from(
        Opening {
            kernel: ground.kernel.clone(),
            exact: Box::new(move || Ok(exact)),
            folder,
            menu_file: menu,
            overlay: None,
            gate: &gate,
            disk: None,
        },
        Some((pending.clone(), &mut |done, total| ground.goes_on(done, total))),
    )
    .map_err(fail)?;
    turns.layer().map_err(fail)?.enable_journal_exit();
    let named = json::object([("session", text(&recorded.session))]);
    let receipt = checked(turns.invoke("session.resume", named).map_err(fail)?)?;
    let pinned = turns.pinned_menu().map_err(fail)?;
    let pin = (Some(pinned.identity.clone()), Some(pinned.order.clone()));
    if recorded.menus.iter().any(|menu| *menu != pin) {
        return Err(fail("the session used a different twist menu"));
    }
    let head = turns.head().map_err(fail)?;
    let pos = turns.position();
    if pos.order != recorded.count || pos.revision.digest != recorded.end || head.digest() != recorded.end {
        return Err(fail("the replay did not reach the recorded head"));
    }
    let workspace = load_workspace(folder, &mut turns)?;
    let first = recorded.first.as_deref();
    if matches!(first, Some("session.new" | "session.practice"))
        && !folder.join(INVENTORY).try_exists().map_err(storage)?
    {
        return Err(fail("missing session inventory"));
    }
    let new = first == Some("session.new");
    let has_previous = new
        && (ground.origins.iter().any(|solve| solve == folder)
            || folder.join(PREVIOUS).try_exists().map_err(storage)?
            || !folder.join("start").join("journal").is_file());
    let new_start = new.then_some(recorded.moves.max(1));
    let practice = (first == Some("session.practice")).then_some(recorded.start);
    let reader = ground.overlay.as_ref().filter(|_| practice.is_some());
    let theirs = reader.map_or(Ok(None), |reader| reader.read(folder, &mut turns)).map_err(fail)?;
    let texts = reader.and_then(|reader| reader.texts(folder));
    let place = Place { folder: folder.into(), menu: menu.into(), disk, workspace, has_previous, new_start, practice };
    Ok(Box::new(Ready { place, turns, head, receipt, pending, torn_journal, seen, untold: None, theirs, texts }))
}

fn invoke(shell: &mut ShellHost, row: &str, args: Value) -> Result<Receipt, Failure> {
    if row == "session.new" {
        pause(shell);
    }
    let answer = shell.turns()?.invoke(row, args);
    shell.reconcile();
    checked(answer.map_err(fail)?)
}

pub(super) fn pause(shell: &mut ShellHost) {
    if let Some(turns) = shell.turns.as_mut() {
        if turns.layer().is_ok_and(|layer| layer.timer_open()) {
            let _ = turns.invoke("session.timer.stop", json::object([]));
            shell.reconcile();
        }
    }
}

/// [`Services::drafts`](crate::services::Services::drafts) of the open session, for the answer of the row that opened it.
fn drafts(shell: &mut ShellHost) -> Value {
    shell.turns.as_mut().map_or(Value::Null, |turns| turns.services().drafts())
}

fn install(shell: &mut ShellHost, row: &str, ready: Box<Ready>) -> Receipt {
    // Nothing can refuse the switch any more.
    let agreed = shell.lifecycle.gives_up.take();
    if let (Some(agreed), Some(turns)) = (agreed, shell.turns.as_mut()) {
        turns.services().give_up(&shell.opening, &agreed);
    }
    if shell.turns.is_some() {
        if row != "session.new" {
            pause(shell);
        }
        shell.finish_retirement();
        let _ = shell.sync_preview();
        crate::solves::note(shell);
    }
    overlay::practice::enter(shell, ready.theirs);
    (shell.lifecycle.active, shell.lifecycle.texts) = (Some(ready.place), ready.texts);
    shell.lifecycle.opening = Some((row.to_owned(), ready.receipt.clone()));
    shell.install_session(ready.turns, ready.head);
    // Only an accepted opening can write its interrupted pause.
    pause(shell);
    shell.note_last();
    crate::lessons::used::opens(shell);
    crate::backup::follow(shell);
    ready.receipt
}

/// The copies of the solve's torn journal of which nobody was told yet, the newest last.
fn untold(folder: &Path) -> Result<Vec<PathBuf>, Failure> {
    let (mut live, mut found) = (None, Vec::new());
    for entry in fs::read_dir(folder).map_err(storage)? {
        let entry = entry.map_err(storage)?;
        let copy = entry.path();
        if !entry.file_name().to_str().and_then(|s| s.strip_prefix("recovery-")).is_some_and(hex)
            || !entry.file_type().map_err(storage)?.is_dir()
            || !fresh::there(&copy.join(UNREPORTED)).map_err(storage)?
            || fresh::is_unfinished(&copy).map_err(storage)?
        {
            continue;
        }
        let bytes = read_optional(&copy.join("journal"))?.unwrap_or_default();
        let scan = c600_session::journal::scan(&bytes);
        // The solve's own journal is read only where there is a copy to compare it with.
        let live = match &mut live {
            Some(live) => live,
            none => none.insert(fs::read(folder.join("journal")).map_err(storage)?),
        };
        if scan.tail == c600_session::journal::Tail::Torn && live.starts_with(&bytes[..scan.end as usize]) {
            let made = fs::metadata(copy.join(UNREPORTED)).and_then(|marker| marker.modified()).map_err(storage)?;
            found.push((made, copy));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, copy)| copy).collect())
}

/// Accepts the opening of the solve that was asked for, cuts its torn journal, and switches to it.
fn resumed(shell: &mut ShellHost, ready: Box<Ready>) -> Result<RouteOutcome, Failure> {
    let folder = ready.place.folder.as_path();
    let torn_recovery = match &ready.torn_journal {
        // Before the cut a copy of the journal as it is now is whole and durable, whatever earlier tries left.
        Some(raw_bytes) => {
            let recovery = folder.join(format!("recovery-{}", id()?));
            keep_copy(shell, &recovery, |_, fresh| {
                fresh.file("journal", raw_bytes).and_then(|()| fresh.file(UNREPORTED, &[])).map_err(storage)
            })?;
            Some(recovery)
        }
        // A process can die after the cut and before delivering the answer.
        None => match &ready.untold {
            Some(found) => {
                let waits = |copy: &&PathBuf| fresh::there(&copy.join(UNREPORTED)).unwrap_or(false);
                found.iter().rfind(waits).cloned()
            }
            None => untold(folder)?.pop(),
        },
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
    ground: &Ground,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    fixture: &fixture::Fixture,
) -> Result<(), Failure> {
    if fixture.puzzle == Puzzle::JumbleOn {
        let revision = layer.revision().to_json();
        press(&ground.held, shell, layer, "jumble.on", json::object([("revision", revision)]))?;
    }
    for (done, committed) in fixture.committed.iter().enumerate() {
        if !ground.goes_on(done, fixture.committed.len()) {
            return Err(fail("the opening was stopped"));
        }
        if committed.get("letters").is_some() {
            commit_word(&ground.held, shell, layer, committed.clone())?;
            continue;
        }
        let Value::Object(mut args) = committed.clone() else {
            return Err(fail("invalid fixture press"));
        };
        if args.contains_key("revision") {
            args.insert("revision".into(), layer.revision().to_json());
        }
        press(&ground.held, shell, layer, fixture.puzzle.twist_row(), Value::Object(args))?;
    }
    if head_digest(layer) != fixture.digest || !layer.locked_orbits().is_empty() {
        return Err(fail("the practice head or protection differs from its fixture"));
    }
    Ok(())
}

/// The open solve as a practice copy takes it over, read on the window's thread at the request.
struct Present {
    /// The solver's own turns from the last solved head, or from the solve's start, to this one, and the state there.
    way: WayHere,
    digest: String,
    orbits: Vec<usize>,
    policy: ProtectionMode,
    layers: Vec<CarriedLayer>,
    /// The working orbit, the Target with its wanted piece and the buffers.
    roles: Roles,
    /// The frame that the solver set for the Target, where the copy can have it: how the piece stands at home, or how it
    /// stands at its destination now. Another captured one is of a state that the copy does not pass, and stays behind.
    frame: Option<Frame>,
    draft: CarriedDraft,
    /// The solver's plan as the edits that make it.
    plan: Vec<Value>,
    /// Next as `target.next.set` takes it.
    next: Option<Value>,
    things: things::Present,
}

/// The pair that is Next in `layer`, as the arguments of its row.
fn next_in(layer: &CommandLayer<JournalStore>) -> Result<Option<Value>, Error> {
    let of = |next: &Value, name: &'static str| (name, next.get(name).cloned().unwrap_or(Value::Null));
    Ok(layer.next_piece()?.map(|next| json::object(["piece", "destination"].map(|name| of(&next, name)))))
}

/// What a worker needs to copy the scripts of the open solve. Nothing is read here.
fn scripts(shell: &mut ShellHost) -> Result<things::Scripts, Failure> {
    let (bench, texts) = (shell.bench.clone(), shell.bench.texts());
    let account = crate::overlay::practice::account_folder(shell.overlay.as_ref());
    let turns = shell.turns()?;
    let solve = turns.folder().to_owned();
    let (folders, unsaved) = match turns.services().documents() {
        Ok((folders, documents)) => (Ok(folders.clone()), documents.with(|store| store.unsaved_scripts())),
        Err((_, why)) => (Err(why), Vec::new()),
    };
    Ok(things::Scripts { folders, bench, texts, account, solve, unsaved })
}

/// What `session.practice` by `args` copies when they name no fixture: the open solve as it is now.
fn present(shell: &mut ShellHost, args: &Value) -> Result<Option<Present>, Failure> {
    let kinds = things::taken(args)?;
    if args.get("fixture").is_some() {
        return Ok(None);
    }
    match &shell.lifecycle.active {
        None if shell.turns.is_some() => return Err(fail("a measured run has no practice copy")),
        None => return Err(fail("practice requires an open solve")),
        Some(place) if place.practice.is_some() => {
            return Err(fail("this is a practice copy already: make the copy from the solve itself"));
        }
        Some(_) => {}
    }
    // A consent that ended has ended in the copy as well.
    overlay::write_ends(shell);
    let (carried, scripts) = (Carried::of(shell.overlay.as_ref()), scripts(shell)?);
    let layer = shell.turns()?.layer().map_err(fail)?;
    let way = layer.way_here().map_err(store_error)?;
    let (digest, orbits) = (head_digest(layer), layer.locked_orbits().to_vec());
    let mut roles = layer.roles().map_err(store_error)?;
    // Without a turn there is no earlier state that the copy could name an old Target at, and a fresh one it is not.
    roles.target = roles.target.filter(|target| target.current || !way.letters.is_empty());
    let frame = layer.target_frame().map_err(store_error)?.filter(|_| roles.target.is_some());
    let frame = frame.filter(|set| set.frame == Frame::Home || set.stands == Some(true)).map(|set| set.frame);
    let (policy, layers) = (layer.policy(), layer.carried_layers().map_err(store_error)?);
    let (plan, next) = (layer.plan_edits(), next_in(layer).map_err(store_error)?);
    let (draft, things) = (layer.carried_draft(), things::Present::of(layer, kinds, carried, scripts));
    Ok(Some(Present { way, digest, orbits, policy, layers, roles, frame, draft, plan, next, things }))
}

/// One step of the making of a copy.
enum Making {
    /// The way there, as one commit.
    Way,
    Row(&'static str, Value),
    Draft,
}

/// `letters` as a recipe. One step of it holds as many letters as the kernel takes in one word.
fn steps_of(letters: &[i64]) -> Value {
    let word = |letters: &[i64]| {
        let moves = letters.iter().copied().map(Value::Int).collect();
        json::object([("kind", text("word")), ("moves", Value::Array(moves))])
    };
    Value::Array(letters.chunks(100_000).map(word).collect())
}

/// The rows that name `roles` again. The orbit comes first, since its row lets go of the others.
fn naming(roles: &Roles) -> Vec<Making> {
    let mut rows = Vec::new();
    if let Some(orbit) = roles.orbit {
        rows.push(Making::Row("orbit.switch", json::object([("orbit", Value::Int(orbit))])));
    }
    for (role, buffer) in ["A", "B"].into_iter().zip(&roles.buffers) {
        let args = buffer.as_ref().map(|at| [("role", text(role)), ("position", Value::Int(at.position))]);
        rows.extend(args.map(|args| Making::Row("buffer.assign", json::object(args))));
    }
    if let Some(target) = &roles.target {
        let args = [("piece", Value::Int(target.wanted)), ("destination", Value::Int(target.place.position))];
        rows.push(Making::Row(solving::TARGET_ROW, json::object(args)));
    }
    rows
}

/// Writes the draft of the solve in its copy: a scramble by the row that drew it, and any other draft by its letters, with
/// the way of the table around Core by the row that put it there.
fn redraft(
    held: &Held,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    draft: &CarriedDraft,
) -> Result<(), Failure> {
    if let Some(args) = &draft.scramble {
        return press(held, shell, layer, "session.scramble", args.clone()).map(drop);
    }
    for (n, phase) in [(1, "Core"), (0, "Prepare"), (2, "Cleanup")] {
        if n == 0 {
            if let Some(way) = &draft.way {
                // A refusal writes nothing, and the letters come below.
                held.invoke(shell, layer, "setup.row.use", way.clone()).map_err(store_error)?;
            }
        }
        if layer.current_draft().map_err(store_error)?[n] != draft.words[n] {
            let word = json::object([("recipe", steps_of(&draft.words[n]))]);
            press(held, shell, layer, solving::EDIT_ROW, json::object([("phase", text(phase)), ("word", word)]))?;
        }
    }
    Ok(())
}

/// Makes the copy of the present state: the way there as one commit, letter for letter, then the policy, the locks, what the
/// solver named, the draft, the plan and Next, each by its own row. A Target that the puzzle has turned away from is named
/// before the way, so it is an old one in the copy too, and with it a way of the table that leads to it.
fn repeat(
    ground: &mut Ground,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    present: &Present,
) -> Result<(), Failure> {
    let old = present.roles.target.as_ref().is_some_and(|target| !target.current);
    let drafted = present.draft.words.iter().any(|word| !word.is_empty());
    let draft = |now: bool| (drafted && now).then_some(Making::Draft);
    // A scramble that stands in the draft would make the way a scramble's commit, and so another solve.
    let early = old && present.draft.scramble.is_none();
    let mut presses = if old { naming(&present.roles) } else { Vec::new() };
    presses.extend(draft(early));
    presses.extend((!present.way.letters.is_empty()).then_some(Making::Way));
    if present.policy != ProtectionMode::Net {
        let args = [("policy", text(c600_command::store::policy_name(present.policy))), ("confirm", Value::Bool(true))];
        presses.push(Making::Row("protection.policy.set", json::object(args)));
    }
    if !present.orbits.is_empty() {
        let orbits = present.orbits.iter().map(|orbit| Value::Int(*orbit as i64)).collect();
        presses.push(Making::Row("protection.orbit.set", json::object([("orbits", Value::Array(orbits))])));
    }
    presses.extend(present.things.locking(&present.layers, layer));
    if !old {
        presses.extend(naming(&present.roles));
    }
    if let Some((target, frame)) = present.roles.target.as_ref().zip(present.frame) {
        let args = [("position", Value::Int(target.place.position)), ("frame", text(frame.name()))];
        presses.push(Making::Row(frame::SET, json::object(args)));
    }
    presses.extend(draft(!early));
    let planned = |edits: &[Value]| json::object([("plan", Value::Array(edits.to_vec()))]);
    let planned = present.plan.chunks(plan::EDITS).map(planned).map(|edits| Making::Row(plan::SET, edits));
    presses.extend(planned.chain(present.next.clone().map(|next| Making::Row(next::SET, next))));
    // The copy is made and then replayed, with its start.
    let steps = presses.len();
    ground.part(0, 2 * steps + 1);
    for (done, step) in presses.into_iter().enumerate() {
        if !ground.goes_on(done, steps) {
            return Err(fail("the opening was stopped"));
        }
        let held = &ground.held;
        match step {
            Making::Way => {
                let preview =
                    rebuild_word(held, shell, layer, c600_command::draft_args(&steps_of(&present.way.letters)))?;
                let args = json::object([("preview", Value::Int(preview as i64))]);
                press(held, shell, layer, "operation.execute", args)?;
            }
            Making::Row(row, args) => drop(press(held, shell, layer, row, args)?),
            Making::Draft => redraft(held, shell, layer, &present.draft)?,
        }
    }
    ground.part(steps, 2 * steps + 1);
    let protection = (layer.locked_orbits(), layer.policy());
    let named = layer.roles().map_err(store_error)? == present.roles;
    let drafted = layer.current_draft().map_err(store_error)? == present.draft.words;
    let held = |layers: &[CarriedLayer]| layers.iter().map(CarriedLayer::read_in).collect::<Vec<_>>();
    let locked = protection == (&present.orbits, present.policy)
        && held(&layer.carried_layers().map_err(store_error)?) == held(&present.layers);
    let planned = layer.plan_edits() == present.plan && next_in(layer).map_err(store_error)? == present.next;
    if head_digest(layer) != present.digest || !(locked && named && drafted && planned) {
        return Err(fail("the practice copy differs from the solve"));
    }
    Ok(())
}

/// Commits a word with Jumble on. `args` are those of `jumble.word.commit` but for the preview, and their revision is that of
/// the moment: the word commits only as the preview it names (K2 P4, rule 2).
pub(crate) fn commit_word(
    held: &Held,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    args: Value,
) -> Result<Receipt, Failure> {
    let Value::Object(mut args) = args else { return Err(fail("invalid fixture press")) };
    let letters = args.get("letters").cloned().unwrap_or(Value::Null);
    let draft = json::object([("draft", json::object([("letters", letters)]))]);
    let preview = rebuild_word(held, shell, layer, draft)?;
    if args.contains_key("revision") {
        args.insert("revision".into(), layer.revision().to_json());
    }
    args.insert("preview".into(), Value::Int(preview as i64));
    press(held, shell, layer, "jumble.word.commit", Value::Object(args))
}

/// Prepares a word commit of a session that is rebuilt from what it copies, before any display shows it: the preview of
/// `draft`, and the frame of the rebuild, which comes before every frame of a device. The preview's number.
///
/// This is the one place in the program where no real frame stands behind a commit. It may be so because no solver
/// decides here: `session.practice` replays the letters of a fixture file, in the file's order, or the turns that the
/// solver made in the open solve, in theirs, into a new practice session that no window shows yet, and the session opens
/// only if it reaches the digest that the file or the solve names; and the build makes the start of a level of the jumbled
/// puzzle this way ([`start`]). The words of a solve never come this way.
fn rebuild_word(
    held: &Held,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    draft: Value,
) -> Result<u64, Failure> {
    let receipt = held.invoke(shell, layer, "operation.preview", draft).map_err(store_error)?;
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
    held: &Held,
    shell: &mut Shell,
    layer: &mut CommandLayer<JournalStore>,
    row: &str,
    args: Value,
) -> Result<Receipt, Failure> {
    checked(held.invoke(shell, layer, row, args).map_err(store_error)?)
}

/// A new solve or practice copy that was asked for, and where it goes.
struct Plan {
    row: String,
    args: Value,
    menu: PathBuf,
    folder: PathBuf,
    session: String,
    puzzle: Puzzle,
    /// The open solve at the request.
    source: Option<Place>,
    /// What a practice copy is made of, when that is no fixture.
    present: Option<Present>,
    /// The slot map that the solver set in the open solve, if they set one: it stays theirs in the new one. A copy of the
    /// present state has it among its things, or not, as the solver chose.
    slots: Option<SlotMap>,
    /// Whether the window goes there. Otherwise the open solve stays open.
    open: bool,
}

fn plan(shell: &mut ShellHost, row: &str, args: &Value, present: Option<Present>) -> Result<Plan, Failure> {
    let menu = menu(shell, args)?;
    let puzzle = if row == "session.new" {
        match args.get("puzzle") {
            None => Puzzle::JumbleOff,
            Some(Value::String(name)) => {
                Puzzle::from_name(name).ok_or_else(|| form("puzzle must be `jumble-off` or `jumble-on`"))?
            }
            Some(_) => return Err(form("puzzle must be `jumble-off` or `jumble-on`")),
        }
    } else {
        Puzzle::JumbleOff
    };
    let session = id()?;
    let folder = match field(args, "session") {
        Some(path) => PathBuf::from(path),
        None if args.get("session").is_none() && row == "session.new" => {
            let root = sessions_root().map_err(storage)?;
            fs::create_dir_all(&root).map_err(storage)?;
            root.join(&session)
        }
        _ => return Err(form("a new session folder is required")),
    };
    let folder = new_place(shell, &folder)?;
    let source = shell.lifecycle.active.clone();
    let left = shell.turns.as_mut().filter(|_| source.is_some());
    let slots = left.filter(|_| present.is_none()).and_then(|turns| turns.layer().ok()?.slot_map());
    let open = args.get("open") != Some(&Value::Bool(false));
    Ok(Plan { row: row.to_owned(), args: args.clone(), menu, folder, session, puzzle, source, present, slots, open })
}

/// The place `folder` for a new solve, in the spelling of its parent, if the open session lets one be made there.
fn new_place(shell: &ShellHost, folder: &Path) -> Result<PathBuf, Failure> {
    if !folder.is_absolute() {
        return Err(form("use an absolute session folder"));
    }
    let parent = resolved(folder.parent().ok_or_else(|| fail("no parent folder"))?)?;
    let folder = parent.join(folder.file_name().ok_or_else(|| fail("no session folder name"))?);
    writable_solve(&folder)?;
    let source = &shell.lifecycle.active;
    if shell.turns.is_some() && source.is_none() {
        return Err(fail("a measured run cannot switch solves"));
    }
    if source.as_ref().is_some_and(|place| parent.starts_with(&place.folder)) {
        return Err(fail("choose a separate session folder"));
    }
    Ok(folder)
}

impl Plan {
    /// Tells the open solve of its copy, once.
    fn tell(&self, shell: &mut ShellHost, made: &mut Made) -> Result<(), Failure> {
        if made.receipt.is_none() {
            let start = made.start.take().ok_or_else(|| fail("practice requires an open solve"))?;
            made.receipt = Some(invoke(shell, &self.row, start)?);
        }
        Ok(())
    }
}

/// Makes the new solve beside its place and opens it there as every solve is opened. `begin` tells the open solve of it,
/// once everything is checked and before anything of the new one is written.
fn stage(
    ground: &mut Ground,
    plan: &Plan,
    begin: &mut dyn FnMut(Value) -> Result<(), Failure>,
) -> Result<Replayed, Failure> {
    // The place is looked at and the folder beside it made before anything slow.
    let fresh = Fresh::start(&plan.folder, research::SOLVE).map_err(storage)?;
    let opened = fill(ground, plan, &fresh, begin).and_then(|filled| {
        let mut ready = prepare(ground, &fresh.path(), &plan.menu, fresh.view(""), false)?;
        if ready.turns.puzzle() != filled.puzzle || ready.head.digest() != filled.digest {
            return Err(fail("it does not open as it was made"));
        }
        let again = ready.turns.layer().map_err(fail)?.things(things::ALL);
        if !again.same(&filled.kept) {
            return Err(fail("it does not open with the solver's things"));
        }
        let (theirs, own) = (ready.theirs.as_ref(), filled.own.as_ref());
        if !theirs.map_or(own.is_none(), |theirs| own.is_some_and(|own| theirs.are(own))) {
            return Err(fail("it does not open with the solver's keys and layouts"));
        }
        if !things::there(&ready.place.folder, &filled.kept) {
            return Err(fail("it does not open with the solver's scripts"));
        }
        ready.receipt = filled.receipt;
        Ok((ready, filled.digest, filled.things))
    });
    match opened {
        Ok((ready, digest, things)) => {
            let made = Made {
                unfinished: fresh.beside().to_vec(),
                at: At::Beside(fresh),
                folder: plan.folder.clone(),
                session: plan.session.clone(),
                opens: plan.open,
                digest,
                start: None,
                receipt: None,
                things,
                rescued: None,
                held: Some(std::mem::take(&mut ground.held)),
            };
            Ok(Replayed { ready, made: Some(made), back: None })
        }
        Err((code, why)) => Err((code, fresh.fail(why))),
    }
}

/// Switches to the new solve that the row `row` made. It gets its place here and is opened there, unless a worker did that.
fn raise(shell: &mut ShellHost, row: &str, mut ready: Box<Ready>, mut made: Made) -> Result<RouteOutcome, Failure> {
    let source = shell.lifecycle.active.clone();
    made.publish(&|| true)?;
    made.told();
    // The new solve exists from here on. Until it is open the earlier one stays the active one.
    if row == "session.new" {
        if let Some(from) = &source {
            shell.lifecycle.origins.insert(
                made.folder.clone(),
                Origin { folder: from.folder.clone(), menu: from.menu.clone(), epochs: Vec::new() },
            );
        }
    }
    made.open(&mut ready)?;
    let mut settle = || {
        ready.settle(shell)?;
        // A solve that was rescued keeps its own.
        if made.rescued.is_none() {
            prefer(&mut ready, source.as_ref())?;
        }
        ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)
    };
    settle().map_err(|(code, why)| (code, made.not_open(why)))?;
    let Made { digest, things, rescued, unfinished, .. } = made;
    if let (Some(place), "session.practice") = (source, row) {
        shell.lifecycle.suspended = Some((place, digest));
    }
    // To its layer the rescue is the opening of the new solve.
    let receipt = install(shell, if rescued.is_some() { "session.resume" } else { row }, ready);
    Ok(RouteOutcome { unfinished, things, rescued, ..RouteOutcome::of(receipt) })
}

fn preferences(place: &Place) -> Option<&Value> {
    place.workspace.get("inventory")?.get("preferences")
}

/// A new solve begins with the preferences that the open one has when it is left.
fn prefer(ready: &mut Ready, source: Option<&Place>) -> Result<(), Failure> {
    let Some(now) = source.and_then(preferences).filter(|now| preferences(&ready.place) != Some(now)) else {
        return Ok(());
    };
    let mut inventory = ready.place.workspace.get("inventory").cloned().unwrap_or_else(empty_inventory);
    if let Value::Object(fields) = &mut inventory {
        fields.insert("preferences".into(), now.clone());
    }
    let updated = workspace(&mut ready.turns, inventory)?;
    save(&mut ready.place, updated)
}

fn create(shell: &mut ShellHost, plan: Plan) -> Result<RouteOutcome, Failure> {
    let mut ground = Ground::of(shell);
    let staged = stage(&mut ground, &plan, &mut |start| invoke(shell, &plan.row, start).map(drop));
    ground.back(shell);
    let Replayed { ready, made, .. } = staged?;
    raise(shell, &plan.row, ready, made.ok_or_else(|| fail("no new solve was made"))?)
}

/// What a new session was made as.
struct Filled {
    receipt: Receipt,
    puzzle: Puzzle,
    digest: String,
    /// The things that it has, and what its answer says of them.
    kept: Things,
    /// The customisations that it has of its own.
    own: Option<File>,
    things: Option<Value>,
}

/// Makes everything of the new session in `fresh`; its layer and disk are gone again at the end.
fn fill(
    ground: &mut Ground,
    plan: &Plan,
    fresh: &Fresh,
    begin: &mut dyn FnMut(Value) -> Result<(), Failure>,
) -> Result<Filled, Failure> {
    let Plan { row, args, menu, session, source, present, slots, mut puzzle, .. } = plan;
    let named = if row == "session.practice" && present.is_none() {
        if source.is_none() {
            return Err(fail("practice requires an open solve"));
        }
        Some(Path::new(field(args, "fixture").ok_or_else(|| form("a practice fixture is required"))?))
    } else {
        None
    };
    // Checked before the journal is made, so that a first `jumble.on` is made with the very menu that was checked.
    let exact = ground.exact()?;
    let first_menu = checked_menu(exact.clone(), menu, &ground.gate()?).map_err(fail)?;
    let pins = (first_menu.identity.clone(), first_menu.order.clone());
    // The start of a level. The copy begins at its state, or behind its one word, and tells nothing of a way there.
    let lesson = named.filter(|path| start::is(path));
    let lesson = lesson.map(|path| start::read(&ground.kernel, &exact, &first_menu, path)).transpose().map_err(fail)?;
    let (at, behind) = match lesson.map(|start| start.begin) {
        Some(Begin::State(state)) => (Some(state), None),
        Some(Begin::Word(word)) => (None, Some(word)),
        None => (None, None),
    };
    // The parts of the opening: the replay of a fixture, its presses done again, and the replay of the copy.
    let told = at.is_none() && behind.is_none();
    let mut parts = (0, 1);
    let fixture = if let Some(word) = behind {
        puzzle = word.puzzle;
        let steps = word.committed.len() + 1;
        parts = (steps, 2 * steps + 1);
        ground.part(0, parts.1);
        Some(word)
    } else if let (Some(path), true) = (named, told) {
        let fixture = fixture::read(path).map_err(fail)?;
        let parent = path.parent().ok_or_else(|| fail("a practice fixture needs a parent folder"))?;
        let directory = parent.join(fixture::SESSION);
        // Read immutable fixtures without opening or requiring a lock file and without any write.
        let disk = SessionDisk::read_only(&directory).map_err(store_error)?;
        let steps = fixture.committed.len() + usize::from(fixture.puzzle == Puzzle::JumbleOn);
        parts = (2 * steps, 3 * steps + 1);
        ground.part(0, parts.1);
        let checked_fixture = prepare(ground, &directory, menu, disk, false)?;
        ground.part(steps, parts.1);
        let history = intact(&checked_fixture.place.disk, None, false)?;
        if checked_fixture.turns.puzzle() != fixture.puzzle
            || checked_fixture.head.digest() != fixture.digest
            || !history.genesis().orbits.is_empty()
            || history.transactions().iter().any(|t| !t.orbits.is_empty())
            || history.genesis().digest != ground.kernel.solved().digest()
            || history.transactions().len() != steps
        {
            return Err(fail("the practice fixture does not match its solving journal"));
        }
        puzzle = fixture.puzzle;
        Some(fixture)
    } else {
        None
    };
    let copied = present.as_ref().map(|p| &*p.digest).or(fixture.as_ref().map(|f| &*f.digest));
    let start = action(session, copied.or(at.as_ref().map(Snapshot::digest)));
    if source.is_some() {
        begin(start.clone())?;
    }

    let store = JournalStore::fresh(fresh).map_err(store_error)?;
    let launch = secret(&fresh.path()).map_err(fail)?;
    let mut layer = Box::new(CommandLayer::new(
        ground.kernel.clone(),
        Table::h08(),
        launch.clone(),
        store,
        session,
        // An imported solve did not begin solved, and its copy has no way there either. Nor did a level's start.
        match (present, at) {
            (Some(present), _) => present.way.start.clone(),
            (None, Some(state)) => state,
            (None, None) => ground.kernel.solved(),
        },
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
                fresh.file("start/lock", &[]).map_err(storage)?;
            }
        }
    }
    // One shell for all of it: two on one secret would mint the same tokens.
    let mut trusted = Shell::new(launch, "start");
    let receipt = press(&ground.held, &mut trusted, &mut layer, row, start)?;
    layer.pin_menu(exact, first_menu).map_err(store_error)?;
    let bring = |present: &Present| present.things.bring(ground, fresh, &mut trusted, &mut layer);
    let mut things = present.as_ref().map(bring).transpose()?;
    let customise = |(present, told): (&Present, &mut things::Told)| present.things.customise(fresh, told);
    let own = present.as_ref().zip(things.as_mut()).map_or(Ok(None), customise)?;
    if let Some(fixture) = &fixture {
        practice(ground, &mut trusted, &mut layer, fixture)?;
        ground.part(parts.0, parts.1);
    } else if let Some(present) = present {
        repeat(ground, &mut trusted, &mut layer, present)?;
    } else if puzzle == Puzzle::JumbleOn {
        let revision = layer.revision().to_json();
        press(&ground.held, &mut trusted, &mut layer, "jumble.on", json::object([("revision", revision)]))?;
    }
    if let Some(slots) = slots {
        let Value::Object(mut args) = slots.to_payload() else { return Err(fail("invalid slot map")) };
        args.remove("model");
        args.insert("expected_map".into(), text(&layer.slot_map_digest()));
        press(&ground.held, &mut trusted, &mut layer, GRIP_REBIND_ROW, Value::Object(args))?;
    }
    let mut initial = args.get("inventory").cloned().unwrap_or_else(empty_inventory);
    if let Value::Object(fields) = &mut initial {
        if let Some(pref) = source.as_ref().and_then(preferences) {
            fields.insert("preferences".into(), pref.clone());
        }
        // What the turns of a level's start were is nobody's to read.
        if let Some(f) = fixture.as_ref().filter(|_| told) {
            fields.insert("start_actions".into(), Value::Array(f.committed.clone()));
        }
    }
    let workspace = workspace_of((session, &layer.revision().identity), (&pins.0, &pins.1), initial)?;
    fresh.file(INVENTORY, workspace.canonical().as_bytes()).map_err(storage)?;
    // What makes a practice copy is no action of the solver in it, so it begins without notes.
    if row == "session.new" {
        fresh.file(NOTES, &layer.store().held_notes()).map_err(storage)?;
    }
    // But whose the words of its draft are goes with them, or a commit there would call them the solver's.
    if let Some(present) = present.as_ref().filter(|present| !present.draft.handed.is_empty()) {
        fresh.file(HANDED, &present.draft.handed).map_err(storage)?;
    }
    let (digest, kept) = (head_digest(&layer), layer.things(things::ALL));
    drop(layer);
    intact(&fresh.view(""), None, false)?;
    Ok(Filled { receipt, puzzle, digest, kept, own, things: things.map(things::Told::answer) })
}

/// A row that replays a journal before it switches solves, in two halves. [`Asked::replay`] needs nothing of the open
/// solve and writes nothing that another program or a later start could take for a solve, so a worker does it beside the
/// frame ([`openings`]). [`Asked::enter`] switches, on the window's thread. The direct call does one after the other.
enum Asked {
    Resume {
        folder: PathBuf,
        menu: PathBuf,
    },
    /// The return from practice to the solve that it was started from.
    Return {
        source: Place,
        fixture: String,
    },
    /// An undo or a rollback across the start of the open solve, back to the one before.
    Undo {
        row: String,
        args: Value,
        place: Place,
        origin: Option<Origin>,
    },
    Practice(Plan),
    /// A new solve of the whole steps of a damaged one.
    Rescue(Rescue),
    /// The solve of a backup, which becomes one of its own.
    Restore(bring_back::Asks),
}

impl Asked {
    /// What the row `row` replays; `None` for one that replays nothing here, or makes a new solve of the open one.
    fn of(shell: &mut ShellHost, row: &str, args: &Value) -> Result<Option<Asked>, Failure> {
        let present = if row == "session.practice" { present(shell, args)? } else { None };
        if let Some((source, fixture)) = &shell.lifecycle.suspended {
            if row == "session.practice" {
                let (source, fixture) = (source.clone(), fixture.clone());
                if field(args, "session") != Some(path_text(&source.folder)?)
                    || field(args, "fixture") != Some(&fixture)
                {
                    return Err(fail("the practice return does not name its solve and fixture"));
                }
                if args.get("open") == Some(&Value::Bool(false)) {
                    return Err(fail("the return from practice opens its solve"));
                }
                return Ok(Some(Asked::Return { source, fixture }));
            }
            if row != "session.reset" {
                return Err(fail("leave practice with a confirmed practice action first"));
            }
        }
        Ok(match row {
            "session.undo" | "session.rollback" => Asked::undo(shell, row, args)?,
            "session.resume" => {
                let menu = menu(shell, args)?;
                let folder = field(args, "session").ok_or_else(|| form("a session folder is required"))?;
                if shell.turns.is_some() && shell.lifecycle.active.is_none() {
                    return Err(fail("a measured run cannot switch solves"));
                }
                Some(Asked::Resume { folder: folder.into(), menu })
            }
            "session.practice" => Some(Asked::Practice(plan(shell, row, args, present)?)),
            rescue::ROW => Some(Asked::Rescue(Rescue::of(shell, args, menu(shell, args)?)?)),
            _ => None,
        })
    }

    /// An undo that stays in the open solve replays nothing. One that leaves it needs the solver's yes to that.
    fn undo(shell: &mut ShellHost, row: &str, args: &Value) -> Result<Option<Asked>, Failure> {
        let crosses = crossing(shell, row, args)?.is_some();
        let Some(place) = shell.lifecycle.active.clone().filter(|place| crosses && place.has_previous) else {
            return Ok(None);
        };
        if args.get("confirm") != Some(&Value::Bool(true)) {
            return Err(leaving(shell, &place));
        }
        let origin = shell.lifecycle.origins.get(&place.folder).cloned();
        Ok(Some(Asked::Undo { row: row.to_owned(), args: args.clone(), place, origin }))
    }

    /// Whether the open solve stays open.
    fn stays(&self) -> bool {
        matches!(self, Asked::Restore(_)) || matches!(self, Asked::Practice(plan) if !plan.open)
    }

    fn replay(&self, ground: &mut Ground) -> Result<Replayed, Failure> {
        let ready = match self {
            Asked::Resume { folder, menu } => {
                let folder = resolved(folder)?;
                writable_solve(&folder)?;
                let disk = research::existing(&folder).map_err(store_error)?;
                prepare(ground, &folder, menu, disk, true)?
            }
            Asked::Return { source, .. } => {
                admission::solve(&source.folder).map_err(store_error)?;
                prepare(ground, &source.folder, &source.menu, source.disk.clone(), false)?
            }
            Asked::Undo { place, origin, .. } => previous(ground, place, origin.as_ref())?,
            Asked::Rescue(rescue) => return rescue.replay(ground),
            Asked::Practice(plan) => {
                let mut start = None;
                let mut staged = stage(ground, plan, &mut |args| {
                    start = Some(args);
                    Ok(())
                })?;
                staged.made.iter_mut().for_each(|made| made.start = start.take());
                return Ok(staged);
            }
            Asked::Restore(asks) => return asks.replay(ground),
        };
        Ok(Replayed { ready, made: None, back: None })
    }

    /// Asks the open solve, if it has a say in that, before a new one gets its place.
    fn begin(&self, shell: &mut ShellHost, replayed: &mut Replayed) -> Result<(), Failure> {
        match (self, &mut replayed.made) {
            (Asked::Practice(plan), Some(made)) => plan.tell(shell, made),
            _ => Ok(()),
        }
    }

    fn enter(self, shell: &mut ShellHost, replayed: Replayed) -> Result<RouteOutcome, Failure> {
        let Replayed { mut ready, made, .. } = replayed;
        // A new solve settles in its own place, once it is there.
        if made.is_none() {
            ready.settle(shell)?;
        }
        match self {
            Asked::Resume { .. } => resumed(shell, ready),
            Asked::Return { fixture, .. } => {
                let press = action(&ready.turns.position().revision.session, Some(&fixture));
                ready.receipt = invoke(shell, "session.practice", press)?;
                ready.pending.clone().accept(ready.turns.position().revision.epoch).map_err(store_error)?;
                shell.lifecycle.suspended = None;
                Ok(RouteOutcome::of(install(shell, "session.practice", ready)))
            }
            Asked::Undo { row, args, .. } => undo(shell, &row, &args, Some(ready)),
            Asked::Rescue(_) => raise(shell, rescue::ROW, ready, made.ok_or_else(|| fail("no new solve was made"))?),
            Asked::Restore(_) => Err(fail("a solve that was brought back stands beside the open one")),
            Asked::Practice(plan) => {
                let mut made = made.ok_or_else(|| fail("no practice copy was made"))?;
                plan.tell(shell, &mut made)?;
                if plan.open {
                    return raise(shell, &plan.row, ready, made);
                }
                drop(ready);
                made.publish(&|| true)?;
                let mut stood = made.stands_beside();
                stood.told();
                Ok(stood.outcome(0))
            }
        }
    }
}

pub(super) fn routed(shell: &ShellHost, row: &str, args: &Value) -> bool {
    let active = shell.lifecycle.active.as_ref();
    matches!(row, "session.new" | "session.reset" | "session.practice" | "session.resume" | rescue::ROW)
        || (row == "session.undo"
            && active.is_some_and(|p| {
                let target = args.get("hint").and_then(|h| h.get("target")).and_then(Value::as_i64);
                target.and_then(|t| u64::try_from(t).ok()).is_some_and(|t| p.undoes_start(t))
            }))
        || (row == "session.rollback"
            && active.is_some_and(|p| {
                let target = args.get("hint").and_then(|h| h.get("target")).and_then(Value::as_i64);
                let inside = |target: i64| p.new_start.is_some_and(|start| (0..start as i64).contains(&target));
                (p.has_previous && target == Some(0)) || (p.longer_start() && target.is_some_and(inside))
            }))
        || past_the_start(shell, row, args)
}

/// Whether an undo, of a step, of many or of a part of one, or a way to another step would take a practice copy back past
/// the state that it was made with.
fn past_the_start(shell: &ShellHost, row: &str, args: &Value) -> bool {
    let Some(start) = shell.lifecycle.active.as_ref().and_then(|place| place.practice) else { return false };
    let number = |value: Option<&Value>| value.and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok());
    let nothing = shell.turns.as_ref().is_some_and(|turns| turns.position().moves.undo == 0);
    match row {
        "session.undo" => nothing,
        "session.rollback" => match number(args.get("hint").and_then(|hint| hint.get("target"))) {
            Some(0) => nothing,
            target => target.is_some_and(|target| target <= start),
        },
        "session.undo.partial" => number(args.get("entry")).is_some_and(|entry| entry <= start),
        "session.branch.select" | "session.branch.open" => {
            let to = number(args.get(if row == "session.branch.open" { "at" } else { "head" }));
            to.zip(shell.turns.as_ref()).is_some_and(|(to, turns)| turns.is_before_the_practice(to))
        }
        _ => false,
    }
}

// Only a key that can undo the initial session switch (or a new solve's start of several actions) needs host participation:
// the first is asked about, and the second goes back over all its steps.
// The normal router still decides focus, repetition, the hint and the action token.
pub(super) fn may_restore(shell: &ShellHost, key: &str) -> bool {
    if !shell.lifecycle.active.as_ref().is_some_and(|p| p.has_previous || p.longer_start()) {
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
        Err(e) => Err(storage(e)),
    }
}

/// Why the way back to the solve before the open one, which is in `place`, is closed where the host does not know that
/// solve: only the program that left it knows its folder, and a solve without a copy of one, as each that was rescued, has
/// no way back at all.
fn no_way_back(place: &Place) -> Failure {
    match fresh::there(&place.folder.join(PREVIOUS)) {
        Ok(true) => fail("cannot undo the new session after a restart; reopen the earlier solve directly"),
        Ok(false) => fail("cannot undo the start of this solve: it has no recovery point of an earlier solve"),
        Err(e) => storage(e),
    }
}

/// Lock and verify the earlier folder before arming the input. A prepared
/// epoch writes nothing until the layer actually admits an opening undo.
fn previous(ground: &mut Ground, place: &Place, origin: Option<&Origin>) -> Result<Box<Ready>, Failure> {
    let origin = origin.ok_or_else(|| no_way_back(place))?;
    let backup = place.folder.join(PREVIOUS);
    if !fresh::there(&backup.join("journal")).map_err(storage)? || fresh::is_unfinished(&backup).map_err(storage)? {
        return Err(fail("the recovery point for the earlier solve is missing or unfinished"));
    }
    if !origin.folder.is_dir() {
        return Err(fail("the earlier session folder is missing"));
    }
    let folder = resolved(&origin.folder)?;
    writable_solve(&folder)?;
    if folder != origin.folder {
        return Err(fail("the earlier session folder changed"));
    }
    let disk = research::existing(&folder).map_err(store_error)?;
    let mut expected = fs::read(backup.join("journal")).map_err(storage)?;
    expected.extend_from_slice(&origin.epochs);
    if fs::read(folder.join("journal")).map_err(storage)? != expected
        || read_optional(&folder.join(INVENTORY))? != read_optional(&backup.join(INVENTORY))?
    {
        return Err(fail("the earlier session changed since the new session was created"));
    }
    prepare(ground, &folder, &origin.menu, disk, false)
}

pub(super) struct Switch {
    ready: Option<Box<Ready>>,
    epoch: Vec<u8>,
    outcome: Arc<Mutex<Option<Fate>>>,
}

/// How the open session's unsaved documents are named to the solver, if it has any: they go with it (K2 P3).
fn unsaved(shell: &mut ShellHost) -> Option<String> {
    let count = shell.turns.as_mut().map_or(0, |turns| turns.services().unsaved());
    (count > 0).then(|| format!("this session has unsaved documents ({count}): save or close them first"))
}

/// Refuses to end the open session, by its close or for another one, over its unsaved documents. Those that the solver agreed
/// to lose with the switch that is asked for stand in no way, and are all there as long as anything can still refuse it.
pub(super) fn nothing_unsaved(shell: &mut ShellHost) -> Result<(), Failure> {
    if let (Some(agreed), Some(turns)) = (&shell.lifecycle.gives_up, shell.turns.as_mut()) {
        if turns.services().unsaved_but(&shell.opening, agreed) == 0 {
            return Ok(());
        }
    }
    unsaved(shell).map_or(Ok(()), |why| Err(fail(format!("KN5:input.confirmation_required: {why}"))))
}

/// Lets the undo of action `target` cross the start of the open solve, to `ready` when it has a solve before it.
fn arm(shell: &mut ShellHost, target: u64, ready: Option<Box<Ready>>) -> Result<Switch, Failure> {
    let place = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no durable solve is open"))?;
    if place.has_previous && ready.is_none() {
        return Err(fail("the earlier solve was not read"));
    }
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

/// Whether an undo at the head as it is now would cross the start of the open solve.
pub(super) fn undo_crosses(shell: &ShellHost) -> bool {
    let target = shell.turns.as_ref().and_then(|turns| turns.position().moves.undo_target);
    shell.lifecycle.active.as_ref().zip(target).is_some_and(|(place, target)| place.undoes_start(target))
}

/// The solve that the undo at the head as it is now would leave the open one for. None where the host does not know it any
/// more, after a restart, or there is none: that undo is refused ([`no_way_back`]).
fn leaves_to(shell: &ShellHost) -> Option<&Origin> {
    let place = shell.lifecycle.active.as_ref().filter(|place| place.has_previous && undo_crosses(shell))?;
    shell.lifecycle.origins.get(&place.folder)
}

fn undo_available(shell: &mut ShellHost) -> bool {
    shell.turns.as_mut().and_then(|t| t.layer().ok()).is_some_and(|layer| layer.availability("session.undo").is_ok())
}

/// Why an undo over the start of the open solve, which is in `place`, does not come by itself. It leaves the solve for the
/// earlier one, and the preview, the jobs and the typed words go with it: so it is asked first, as every other way out of a
/// solve is, and `confirm` is the solver's yes. The key cannot give it. Where the undo could not leave now, that is why.
fn leaving(shell: &mut ShellHost, place: &Place) -> Failure {
    if let Err(busy) = shell.no_opening() {
        return busy;
    }
    let Some(origin) = shell.lifecycle.origins.get(&place.folder) else { return no_way_back(place) };
    let name = origin.folder.file_name().unwrap_or(origin.folder.as_os_str()).to_string_lossy().into_owned();
    let (code, behind) = (c600_command::code::CONFIRMATION_REQUIRED, behind(shell));
    fail(format!("{code}: this undo leaves this solve and goes back to the earlier one, `{name}`{behind}"))
}

/// What the undo over the start of the open solve takes away beside its turns, for the question before it: what stays behind
/// in the solve's folder, which the earlier solve does not have, and what ends because no folder keeps it.
fn behind(shell: &mut ShellHost) -> String {
    let Some(turns) = shell.turns.as_mut() else { return String::new() };
    let (desk, live) = (turns.position().desk.undo, turns.live_jobs());
    let Ok(layer) = turns.layer() else { return String::new() };
    let is_preview = |job: &&JobRow| job.row.as_deref() == Some("operation.preview");
    let previews = live.iter().filter(is_preview).count();
    let preview = previews > 0 || layer.preview().is_some() || layer.word_preview().is_some();
    let counted = |n: u64, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
    let list = |words: [Option<String>; 2]| words.into_iter().flatten().collect::<Vec<_>>().join(" and ");
    let stays = list([
        counted(desk, "step of the desk", "steps of the desk"),
        (!layer.locks().is_empty()).then(|| "the closed locks".to_owned()),
    ]);
    let ends = list([
        preview.then(|| "the preview".to_owned()),
        counted((live.len() - previews) as u64, "running job", "running jobs"),
    ]);
    let told = |words: &str, list: String| if list.is_empty() { list } else { format!("; {words}: {list}") };
    told("what stays behind in this solve", stays) + &told("what ends with it", ends)
}

/// What a key meets that can undo the start of the open solve.
pub(super) enum Start {
    /// Its undo may go over the start, and stays in the solve.
    Open(Switch),
    /// Its undo is not done, and is answered with this.
    Shut(Failure),
}

/// `text` is whether the key was pressed in a text field, which keeps its undo.
pub(super) fn before_key(shell: &mut ShellHost, key: &str, repeat: bool, text: bool) -> Result<Option<Start>, Failure> {
    if repeat || text || !may_restore(shell, key) {
        return Ok(None);
    }
    let Some(place) = shell.lifecycle.active.as_ref() else { return Ok(None) };
    let Some(target) = shell.turns.as_ref().and_then(|t| t.position().moves.undo_target) else { return Ok(None) };
    let (crosses, place) = (place.undoes_start(target), place.clone());
    if !crosses || !undo_available(shell) {
        return Ok(None);
    }
    if place.has_previous {
        let why = leaving(shell, &place);
        // Not `turns()`, which would route the keys behind this one first.
        if let Some(turns) = shell.turns.as_mut() {
            turns.no_undo = Some(why.1.clone());
        }
        return Ok(Some(Start::Shut(why)));
    }
    arm(shell, target, None).map(|switch| Some(Start::Open(switch)))
}

/// What became of the key after [`before_key`]: whether it undid the start. Only the router knows whether the key was an undo.
pub(super) fn after_key(shell: &mut ShellHost, start: Option<Start>) -> Result<bool, Failure> {
    match start {
        None => Ok(false),
        Some(Start::Open(switch)) => crossed(shell, switch),
        Some(Start::Shut(why)) => match shell.turns.as_mut().and_then(|turns| turns.no_undo.take()) {
            Some(_) => Ok(false),
            None => Err(why),
        },
    }
}

/// Only the writer for this input may complete a switch. No other input is
/// drained here and a dropped key cannot write an epoch or undo a record.
fn crossed(shell: &mut ShellHost, Switch { ready, epoch, outcome }: Switch) -> Result<bool, Failure> {
    let turns = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?;
    turns.layer().map_err(fail)?.disarm_opening_undo();
    let result = outcome.lock().unwrap().take();
    let mut written = false;
    if let Some(earlier) = &ready {
        let accepted = earlier.pending.epoch_frame().is_none();
        let uncertain =
            matches!(&result, Some(Fate::RolledBack(error)) if error.code == c600_command::code::COMMIT_FATE);
        if accepted || uncertain {
            let active = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no solve"))?;
            if let Some(origin) = shell.lifecycle.origins.get_mut(&active.folder) {
                // A failed sync may still have put this exact epoch on disk.
                // Compare the whole prefix again under lock on every retry.
                written = accepted || fs::read(origin.folder.join("journal")).map_err(storage)?.ends_with(&epoch);
                if written {
                    origin.epochs.extend(epoch);
                }
            }
        }
    }
    let crossed = match result {
        None => Ok(false),
        Some(Fate::RolledBack(error)) => Err(store_error(error)),
        Some(Fate::Unknown) => Err(fail("the opening undo has unknown_outcome and needs recovery")),
        Some(Fate::Durable) => turns.layer().map_err(fail).and_then(|layer| match layer.recovery() {
            Some(error) => Err(store_error(error.clone())),
            None => Ok(true),
        }),
    };
    match ready {
        Some(earlier) if matches!(crossed, Ok(true)) => drop(install(shell, "session.resume", earlier)),
        // The opening stands in the journal of the earlier solve, which stays closed: the record tells of both.
        Some(mut earlier) if written => {
            let epoch = earlier.turns.position().revision.epoch;
            earlier.turns.solve.open(epoch);
        }
        _ => {}
    }
    crossed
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
        fields.extend(outcome.made.clone().map(|made| ("made".into(), made)));
        fields.extend(outcome.rescued.clone().map(|rescued| ("rescued".into(), rescued)));
        fields.extend(outcome.things.clone().map(|things| ("things".into(), things)));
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

/// Whether `args` have the form that the row `row` takes, with the solver's confirmation where it needs one.
fn admit(row: &str, args: &Value) -> Result<(), Failure> {
    let fields = args.as_object().ok_or_else(|| form("session arguments must be an object"))?;
    let allowed: &[&str] = match row {
        "session.resume" => &["session", "menu", "puzzle"],
        "session.new" => &["session", "menu", "puzzle", "confirm", "inventory"],
        "session.practice" => &["session", "menu", "fixture", "confirm", "open", "things"],
        "session.reset" => &["session", "confirm"],
        "session.undo" | "session.rollback" => &["hint", "confirm"],
        rescue::ROW => &["from", "session", "menu", "steps", "confirm"],
        _ => return Err(fail("unknown lifecycle row")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(form("unknown lifecycle argument"));
    }
    if args.get("open").is_some_and(|open| !matches!(open, Value::Bool(_))) {
        return Err(form("`open` must be true or false"));
    }
    // A rescue without the solver's yes is refused with what it would lose ([`rescue`]).
    if !matches!(row, "session.resume" | "session.undo" | "session.rollback" | rescue::ROW)
        && args.get("confirm") != Some(&Value::Bool(true))
    {
        return Err(fail("KN5:input.confirmation_required: confirm the session action"));
    }
    Ok(())
}

/// The twist menu that `args` name, or the open solve's.
fn menu(shell: &ShellHost, args: &Value) -> Result<PathBuf, Failure> {
    let menu = field(args, "menu")
        .map(PathBuf::from)
        .or_else(|| shell.lifecycle.active.as_ref().map(|p| p.menu.clone()))
        .ok_or_else(|| form("a twist menu is required"))?;
    menu.canonicalize().map_err(storage)
}

fn route_with_outcome(shell: &mut ShellHost, row: &str, args: &Value) -> Result<RouteOutcome, Failure> {
    shell.drain_keys()?;
    if past_the_start(shell, row, args) {
        return Err(store_error(shell.turns()?.layer().map_err(fail)?.nothing_to_undo()));
    }
    admit(row, args)?;
    let leaves = matches!(row, "session.new" | "session.resume" | "session.practice" | rescue::ROW);
    if leaves || row == "session.reset" {
        shell.no_opening()?;
    }
    if leaves && args.get("open") != Some(&Value::Bool(false)) {
        nothing_unsaved(shell)?;
    }
    if let Some(asked) = Asked::of(shell, row, args)? {
        if !leaves {
            shell.no_opening()?;
            nothing_unsaved(shell)?;
        }
        let replayed = grounded(shell, |ground| asked.replay(ground))?;
        return asked.enter(shell, replayed);
    }
    if row == "session.reset" {
        let place = shell.lifecycle.active.as_ref().ok_or_else(|| fail("no durable solve is open"))?.clone();
        let session =
            shell.turns.as_ref().ok_or_else(|| fail("no session is open"))?.position().revision.session.clone();
        if field(args, "session") != Some(&session) {
            return Err(fail(format!("{}: another session is open", code::REVISION_CHANGED)));
        }
        let recovery = place.folder.join(format!("recovery-{}", id()?));
        // The copy has the time as it stops. A reset that is refused below stops none.
        let confirm = args.get("confirm") == Some(&Value::Bool(true));
        let timer_open = shell.turns()?.layer().map_err(fail)?.timer_open();
        if timer_open && shell.turns()?.layer().map_err(fail)?.may_reset(confirm).is_ok() {
            pause(shell);
        }
        keep_copy(shell, &recovery, |shell, fresh| {
            checkpoint(&place.folder, fresh, "")?;
            // A copy that the ordinary opener would refuse, or would open as another solve, is no copy.
            let copy = grounded(shell, |ground| prepare(ground, &fresh.path(), &place.menu, fresh.view(""), false))?;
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
        return undo(shell, row, args, None);
    }
    let plan = plan(shell, row, args, None)?;
    create(shell, plan)
}

/// The action that an undo or a rollback by `args` must be let take back when it crosses the start of the open solve.
fn crossing(shell: &ShellHost, row: &str, args: &Value) -> Result<Option<u64>, Failure> {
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
    Ok(crosses.then(|| place.new_start.unwrap_or(1).min(pos.moves.undo)))
}

/// Undoes by `args`, to `earlier` when that crosses the start of the open solve. The hint decides whether it does, as
/// the history stands now: after a turn that was made meanwhile it names nothing any more, and the layer refuses it.
fn undo(shell: &mut ShellHost, row: &str, args: &Value, earlier: Option<Box<Ready>>) -> Result<RouteOutcome, Failure> {
    let switch = match crossing(shell, row, args)? {
        Some(target) => Some(arm(shell, target, earlier)?),
        None => None,
    };
    let receipt = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?.invoke(row, args.clone());
    shell.reconcile();
    if let Some(switch) = switch {
        crossed(shell, switch)?;
    }
    Ok(RouteOutcome::of(checked(receipt.map_err(fail)?)?))
}

fn report(shell: &mut ShellHost, files: Option<&Value>) -> Result<Value, Failure> {
    let drafts = drafts(shell);
    let leaves_to = leaves_to(shell).map(|origin| path_text(&origin.folder).map(text)).transpose()?;
    let Some(place) = &shell.lifecycle.active else {
        return Ok(json::object([
            ("session", Value::Null),
            ("root", text(path_text(&sessions_root().map_err(storage)?)?)),
        ]));
    };
    let turns = shell.turns.as_mut().ok_or_else(|| fail("no session is open"))?;
    let orbits = turns.layer().map_err(fail)?.locked_orbits().to_vec();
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
        ("undo_leaves_to", leaves_to.unwrap_or(Value::Null)),
        ("workspace", history(position.layout)),
        ("desk", history(position.desk)),
        ("protection", Value::Array(orbits.into_iter().map(|o| Value::Int(o as i64)).collect())),
        ("practice", practice),
        ("copy", Value::Bool(place.practice.is_some())),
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

/// The session goes, however its exit ended, and with it an opening that still runs. Nothing else ends that one: a close that
/// fails leaves the solver both.
fn gone(shell: &mut ShellHost) -> Result<(), Failure> {
    shell.finish_opening();
    shell.finish_retirement();
    let _ = shell.sync_preview();
    closing(&mut shell.lifecycle).map_err(fail)
}

/// Closes the open solve ([`ended`]). Its own exit is the one that pauses a running time. A close that fails keeps the
/// session and gives it its time back.
pub(super) fn close(shell: &mut ShellHost) -> Result<Value, Failure> {
    let running = leave(shell, true);
    let closed = ended(shell);
    if closed.is_err() {
        let runs = leave(shell, false);
        if let Some(turns) = shell.turns.as_mut().filter(|_| running && !runs) {
            let _ = turns.invoke("session.timer.start", json::object([]));
            shell.reconcile();
        }
    }
    closed
}

/// Says whether the open session's next exit is its end ([`CommandLayer::leave`]), and answers whether its time runs.
fn leave(shell: &mut ShellHost, leaves: bool) -> bool {
    let layer = shell.turns.as_mut().and_then(|turns| turns.layer().ok());
    layer.is_some_and(|layer| {
        layer.leave(leaves);
        layer.timer_open()
    })
}

/// The host goes. A solver's window may drop it right behind the exit, without a close; its time is paused then.
pub(crate) fn dropped(shell: &mut ShellHost) {
    let layer = shell.turns.as_mut().and_then(|turns| turns.layer().ok());
    if layer.is_some_and(|layer| layer.time_runs_behind_exit()) {
        pause(shell);
    }
}

/// Product close compares the live head and both histories with a second replay
/// under the still-held lock. A session whose exit failed is still released and reports
/// `pass: false, whole: false` and the reason, but never with unsaved documents
/// ([`failed_exit`]). `log` is what the exit says about the session's log
/// ([`crate::services`]), or null when it failed.
fn ended(shell: &mut ShellHost) -> Result<Value, Failure> {
    let place = shell.lifecycle.active.clone().ok_or_else(|| fail("no solve is open"))?;
    // The exit pauses a running time, so the head that the second replay must reach is the one after it.
    let sent = shell.turns()?.send("app.exit", json::object([]));
    shell.reconcile();
    let expected = shell.turns()?.position().clone();
    let digest = text(&expected.revision.digest);
    let receipt = match sent.map_err(fail)? {
        Ok(Receipt { status: Status::Failed(error) | Status::Refused(error), .. }) | Err(error) => {
            let reason = failed_exit(&error, unsaved(shell))?;
            gone(shell)?;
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
    let replay = grounded(shell, |ground| prepare(ground, &place.folder, &place.menu, place.disk, false))?;
    let mut actual = replay.turns.position().clone();
    actual.revision.epoch = expected.revision.epoch;
    if actual != expected || place.workspace != replay.place.workspace {
        return Err(fail("the durable solve differs from the open solve"));
    }
    crate::solves::note(shell);
    gone(shell)?;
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
    let read = disk.read_once(false).map_err(store_error)?;
    let genesis = read.genesis();
    if genesis.profile != Profile::Solving {
        return Err(fail("the session profile is not solving"));
    }
    let records =
        read.transactions().iter().map(|t| json::object([("row", text(&t.row)), ("post", text(&t.post))])).collect();
    Ok(json::object([
        ("session", text(&genesis.session)),
        ("initial", text(&genesis.digest)),
        ("records", Value::Array(records)),
        ("damage", read.damaged().map_or(Value::Null, |e| text(&store_error(e.clone()).1))),
        ("whole", worth(read.whole().map_err(store_error)?.as_ref())),
    ]))
}

/// What stays of a damaged solve, for a question about it. As in the list of the solves: where no step of the solver's own is
/// whole there is nothing to ask about.
fn worth(whole: Option<&Whole>) -> Value {
    whole.filter(|whole| whole.worth()).map_or(Value::Null, told)
}

/// What stays of the solve in `folder`, without what its journal says. The list, an opening or a rescue that found the damage
/// has read it, and so has an earlier look: a window asks on the frame's thread, right before each question. This reads the
/// journal once where it is another one since.
fn whole_of(folder: &Path) -> Result<Value, Failure> {
    let stamp = Stamp::of(folder);
    if let Some(told) = stamp.as_ref().and_then(rescue::told_before) {
        return Ok(told);
    }
    let Value::Object(mut all) = inspect(folder)? else { unreachable!("an inspection is an object") };
    let told = all.remove("whole").unwrap_or(Value::Null);
    rescue::keep(stamp, told.clone());
    Ok(told)
}

/// The row, its arguments and the files of a request `{row?, args?, files?}`.
#[allow(clippy::type_complexity)]
fn parts(value: &Value) -> Result<(Option<(&str, &Value)>, Option<&Value>), Failure> {
    let object = value.as_object().ok_or_else(|| invalid("expected a session request"))?;
    if object.keys().any(|k| !matches!(k.as_str(), "row" | "args" | "files")) {
        return Err(invalid("unknown lifecycle request field"));
    }
    let files = value.get("files");
    if files.is_some_and(|files| files.as_object().is_none()) {
        return Err(invalid("files must be a JSON object"));
    }
    let Some(row) = value.get("row") else {
        let bare = value.get("args").is_none();
        return if bare { Ok((None, files)) } else { Err(invalid("args requires a row")) };
    };
    let row = row.as_str().filter(|s| !s.is_empty()).ok_or_else(|| invalid("row must be a non-empty string"))?;
    let args =
        value.get("args").filter(|v| v.as_object().is_some()).ok_or_else(|| invalid("args must be a JSON object"))?;
    Ok((Some((row, args)), files))
}

/// The answer of a session request: the open solve, and the receipt of the row that switched to it or changed it.
fn respond(shell: &mut ShellHost, files: Option<&Value>, outcome: Option<RouteOutcome>) -> Result<(), Failure> {
    let mut result = report(shell, files).map_err(|e| match &outcome {
        Some(RouteOutcome { copy: Some(copy), .. }) => kept(shell, copy, e),
        Some(outcome) => notice_error(shell, outcome.torn_recovery.as_deref(), e),
        None => e,
    })?;
    if let (Value::Object(fields), Some(outcome)) = (&mut result, &outcome) {
        fields.insert("receipt".into(), outcome.receipt.to_json());
    }
    answer(shell, result, outcome);
    Ok(())
}

/// What a request other than an inspection asks for.
fn asked_for(shell: &mut ShellHost, value: &Value) -> Result<(), Failure> {
    if let Some(job) = value.get("take") {
        let job = job.as_i64().and_then(|job| u64::try_from(job).ok());
        let job = job.filter(|_| value.as_object().is_some_and(|object| object.len() == 1));
        return shell.take_opening(job.ok_or_else(|| invalid("expected only the number of an opening to take over"))?);
    }
    let (asked, files) = parts(value)?;
    let outcome = match asked {
        Some((row, args)) => Some(route_with_outcome(shell, row, args)?),
        None => {
            shell.drain_keys()?;
            None
        }
    };
    respond(shell, files, outcome)
}

/// UTF-8 JSON `{row, args, files?, gives_up?}`, `{take: job, gives_up?}`, which is [`m6h_lifecycle_take`],
/// `{inspect: folder}` for a read-only journal prefix, or `{files?}` for the open solve. Read the response with `m6h_answer`. Its `copy` says whether the open solve is a
/// practice copy, also one that was opened by itself; `practice` names the solve to go back to while one waits.
///
/// A row that leaves the open solve, and a taking over, is refused over its unsaved documents. `gives_up` says which of them
/// the solver agreed to lose with it, as an exit expects them: `{"opening", "unsaved": [{"document", "number", "edit"}, ...]}`.
/// They stand in no way then, as long as each is as it was shown; one that was saved or closed since may be named. They are
/// open until nothing can refuse the switch any more, so a request that fails leaves the open solve with all of them.
///
/// `session.practice` `{session, menu?, fixture?, open?, things?, confirm}` makes a practice copy in the new folder
/// `session`: of the fixture file `fixture`, or, without one, of the open solve as it is at the call, by the solver's own
/// turns and with its policy and its locks. That is refused with Jumble on, in a measured run and in a practice copy. With
/// `"open": false` the open solve stays open, whatever is unsaved in it, and the answer has the copy as `made`,
/// `{folder, session, fixture}`; the fixture of a copy of the present state is the digest of that state. Practice ends
/// where it began: an undo, a rollback and a partial undo past the start of a copy are refused with
/// `KN5:stale.undo_superseded: the practice starts here`.
///
/// A copy of the open solve takes the solver's own things along, so many as `things` allows:
/// `{macros?, filters?, keys?, layouts?, scripts?}`, each a boolean and true where it is missing. What is changed in the copy
/// stays there. The answer has `things`, `{"came": [{"count", "kind"}], "stayed": [{"count", "kind", "names", "reason",
/// "why"}]}`, with the `reason` `left_out`, `of_the_solve`, `unusable` or `safe_mode` ([`things`]).
///
/// `session.rescue` `{from, session?, menu?, steps, confirm}` makes a new solve of the whole steps of the damaged solve in
/// the folder `from` and opens it (K2 W12, draft). It goes to the new folder `session`, or beside the user's other solves as
/// `NAME-rescued`. `steps` is the number of whole steps that the solver said yes to. With another number, or without
/// `confirm`, it is refused with `KN5:input.confirmation_required` and the sentence that says how many steps are whole and
/// how many are lost; `{inspect: folder}` and the list of the solves have that sentence and the number as `whole`,
/// `{steps, lost, least, says}`. The answer has it as `rescued`, with `from`. The damaged folder is only read.
///
/// An undo over the start of a new solve leaves it for the solve before it, and the host does not do that by itself (K2,
/// draft). The undo key, `session.undo` and a `session.rollback` to the start, by whichever call they come, are refused with
/// [`M6H_E_SESSION`] and `KN5:input.confirmation_required: ` before a sentence that names the earlier solve, the steps of the
/// desk and the closed locks that stay behind in this one, and the preview and the jobs that end with it. Nothing has
/// happened then: the time runs on, and the preview, the jobs and the texts are there. What the window sends:
///
/// 1. After that refusal, `{}`. In its answer `undo_leaves_to` is the folder of the earlier solve and `mechanical.undo` the
///    hint. Where `undo_leaves_to` is null there is nothing to ask any more: a key that was pressed behind the undo has turned
///    the open solve since.
///    It is about the undo of the newest step alone. A `session.rollback` to the start that is refused like this leaves the
///    solve from every later step, too, where it is null: there the refusal's own sentence is the question.
/// 2. After the solver's yes, `{"row": "session.undo", "args": {"hint": HINT, "confirm": true}}` with that hint, here or by
///    [`m6h_lifecycle_start`] and [`m6h_lifecycle_take`]; or the refused row itself, with `confirm` added.
///
/// That call checks the earlier solve and the unsaved documents, and says why it cannot leave. When the hint is no longer
/// the newest step it is refused with `KN5:stale.undo_superseded` and undoes nothing. Its `confirm` is the yes to the locks
/// that the undone steps let go, too. After a restart of the program the way back is not known, and a rescued solve has
/// none: the key and the rows say so in place of the question, and `undo_leaves_to` is null. The host says every refusal of
/// the undo key with a sentence for the solver, and does nothing then: a window that does not show it leaves them with a
/// key that does nothing.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_lifecycle(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            let mut value = json::parse(utf8(request, len, "session request")?.as_bytes())
                .ok()
                .filter(|v| v.as_object().is_some())
                .ok_or_else(|| invalid("expected a session request"))?;
            let object = value.as_object().ok_or_else(|| invalid("expected a session request"))?;
            if object.contains_key("inspect") {
                let short = object.get("whole") == Some(&Value::Bool(true));
                let folder = field(&value, "inspect")
                    .filter(|_| object.len() == 1 + usize::from(short))
                    .ok_or_else(|| invalid("expected only a session folder to inspect"))?;
                let folder = Path::new(folder);
                answer(
                    shell,
                    if short { json::object([("whole", whole_of(folder)?)]) } else { inspect(folder)? },
                    None,
                );
                return Ok(());
            }
            let gives = match &mut value {
                Value::Object(object) => object.remove("gives_up"),
                _ => None,
            };
            if gives.is_some() && value.get("row").is_none() && value.get("take").is_none() {
                return Err(invalid("gives_up requires a row or an opening to take over"));
            }
            shell.lifecycle.gives_up = gives.as_ref().map(crate::services::gives_up).transpose()?;
            let done = asked_for(shell, &value);
            // The yes is to this request and to no later one.
            shell.lifecycle.gives_up = None;
            done
        })
    }
}

/// Opens a solve beside the frame: `request` is [`m6h_lifecycle`]'s `{row, args, files?}` with a row that replays a
/// journal before it switches solves: `session.resume`, `session.practice`, there and back, and a `session.undo` or
/// `session.rollback` across the start of the open solve, with the solver's `confirm`. The call answers at once. `*out_job`
/// gets the opening's number, a live job of the owner [`crate::results::M6H_JOB_OPENING`] with its transactions as
/// progress, or 0 when the request replays nothing long: then nothing has begun, and it belongs to [`m6h_lifecycle`]. A
/// request that is refused here is refused as there, with the same code and words, and has no number.
///
/// The open solve stays usable. Another opening, `session.new`, `session.reset`, an undo to the solve before, by its row
/// or its key, and a measured session are refused with `KN7:busy.lane_full` until the opening has its receipt. The job is
/// `waiting` once the solve stands: [`m6h_lifecycle_take`] switches to it, and [`crate::results::m6h_job_cancel`] drops
/// it, running or waiting. [`crate::m6h_close_session`] stops an opening with the session, and leaves it when that stays.
///
/// A practice copy of the open solve is one of the moment of this call, whatever the solver turns meanwhile. One with
/// `"open": false` is taken over like every opening: until then its folder is not there.
///
/// Every number gets one receipt with it as `job`. An opening that is refused gets it at the pump after that, `refused`
/// with the words that the direct call would have answered, and a stopped one, `cancelled` with `KN7:cancelled.by_user`,
/// once its worker let go of the folder. The receipt of a solve that was taken over is the new session's.
///
/// A plain start of the program sends `session.resume` `{"last": true, menu}` as its first request, and no other window
/// does. It opens the solve that stood open last in such a window, and answers `{last}`, its folder's name, or null and
/// no job where the user has no solve yet. Whatever keeps it from the solve is refused with a reason that names no path;
/// a start that ended the program is not repeated.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes and `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_lifecycle_start(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let value = json::parse(utf8(request, len, "session request")?.as_bytes())
                .map_err(|_| invalid("expected a session request"))?;
            let (asked, files) = parts(&value)?;
            let (row, args) = asked.ok_or_else(|| invalid("an opening needs its row"))?;
            shell.drain_keys()?;
            out_job.write(match args.get("last") {
                Some(_) => shell.open_last(row, args, files.cloned())?,
                None => begin(shell, row, args, files.cloned())?,
            });
            Ok(())
        })
    }
}

/// The number of the opening that the row `row` begins, or 0.
fn begin(shell: &mut ShellHost, row: &str, args: &Value, files: Option<Value>) -> Result<u64, Failure> {
    admit(row, args)?;
    let Some(asked) = Asked::of(shell, row, args)? else { return Ok(0) };
    shell.no_opening()?;
    Ok(shell.open_beside(asked, row, files))
}

/// Switches to the solve of the opening `job`, whose job waits, and answers as [`m6h_lifecycle`] does for the request
/// that began it, with the same codes and words ([`crate::m6h_answer`], [`crate::m6h_last_error`]). What the open solve
/// must agree to is asked now. Unsaved documents refuse the call with `KN5:input.confirmation_required` and leave the
/// opening waiting, as does a call before the solve stands (`KN7:busy.lane_full`). Every other refusal ends the opening
/// and changes nothing else. An opening that has ended answers why, if it was the newest, and an unknown number
/// [`M6H_E_INVALID_ARGUMENT`].
///
/// A new solve, which is a practice copy or one that is brought back ([`crate::backup::m6h_backup_restore`]), gets its place
/// beside the frame too. The first call begins that and answers `KN7:busy.lane_full`, and so does each further one until the
/// solve has it. One that needs no switch ends its opening then, with its receipt, and a call answers what was made. One
/// that does is open there by then, and its job waits once more for the call that switches. When the opening is stopped after
/// that, the solve stays at its place, and the receipt names it.
///
/// # Safety
/// The handle is live and exclusive.
#[no_mangle]
pub unsafe extern "C" fn m6h_lifecycle_take(handle: *mut ShellHost, job: u64) -> i32 {
    unsafe { with_host(handle, |shell| shell.take_opening(job)) }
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
            let saved = save(place, updated);
            crate::backup::follow(shell);
            saved?;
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
