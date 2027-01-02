//! "Import from 0.4", the host's half (K2, draft): a look at what the solver chose, and a new solve made of one 0.4 solve.
//! The calls with their JSON, the codes and what must never happen: `docs/progress/1.0/k2-import-host.md`.
//!
//! - One worker thread does both with the pipeline of `c600-migrate`, which the command-line tool `c600-import` runs too: a
//!   copy of the 0.4 database under 0.4's own lock and under a watch, and its conversion to a package. A look ends there and
//!   throws the package away. So what it says is what an import would come to, and not a guess.
//! - An import publishes the package in the folder beside the new solve's place ([`Fresh`]), begins the solve's journal at
//!   the imported head, opens the whole once as every solve is opened, and gives it its name in one rename.
//! - The solve that is open has no part in it. The new one is opened later, by `session.resume`.
//! - Every import that got a number has one receipt that names it. A stop holds until the last moment before the rename
//!   ([`Course::place`]); from then on it is told that it came too late.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use c600_command::code::{BY_USER, CONFIRMATION_REQUIRED, LANE_FULL, SESSION_EXISTS};
use c600_command::{CommandLayer, Table};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_migrate::import::{self as pipeline, Built, Origin, Temporary, Unlike};
use c600_migrate::package::{Collateral, Options, Replay, ReplayedPath};
use c600_migrate::publish::publish;
use c600_migrate::replay::KernelReplay;
use c600_migrate::report::Report;
use c600_migrate::source::{self, Barrier, Hooks, SourceRequest};
use c600_platform::fault;
use c600_platform::legacy::{directory_watch, DirectoryWatch};
use c600_session::code::DISK_FULL;
use c600_session::disk::Disk;
use c600_session::persist::codec::Json;
use c600_session::persist::codes::{FORMAT, SIZE};
use c600_session::persist::migrate::{PublishError, Publisher, UNKNOWN_OUTCOME};
use c600_session::persist::Refusal as Refused;
use c600_session::{fresh, sessions_root, Fresh, JournalStore, NotOpen, NOTES};

use super::openings::{nowhere, Ground};
use super::{
    empty_inventory, fail, field, id, invalid, menu, ordinary, path_text, preferences, prepare, secret, store_error,
    text, workspace_of, writable_solve, INVENTORY,
};
use crate::computing::Worker;
use crate::evidence::{Fate, Solve, Work};
use crate::results::{JobRow, Outcome, Refusal, Source, Step, M6H_JOB_IMPORT};
use crate::turns::checked_menu;
use crate::{research, utf8, with_host, Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

/// The version of this module's answers.
const VERSION: i64 = 1;
/// The numbers of the imports begin here: above every opening's (`openings.rs`), and exact as floating-point ones too.
const FIRST: u64 = 3 << 51;
/// The solves that one look at a folder reads at most.
const SOLVES: usize = 64;
/// 0.4's database, by which its session folder is known.
const DATABASE: &str = "session.sqlite3";
/// The pointer of a publication (FP.28), by which an imported solve is known.
pub(super) const POINTER: &str = "active";
/// The parts of an import, in their order. A look has the first two.
const PARTS: [&str; 5] = ["copy", "convert", "publish", "build", "place"];

/// Where the worker is, for a test that holds it there ([`ShellHost::watch_imports`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportStep {
    /// Before anything is looked at.
    Began,
    /// The staged copy stands, and the 0.4 folder is still locked.
    Copied,
    /// Before a commit is replayed, in the conversion and again in the publication.
    Replaying,
    /// The package is built.
    Packed,
    /// The package is published in the folder beside the new solve's place.
    Published,
    /// The new solve is whole, was opened once, and stands beside its place.
    Made,
    /// The last moment at which a stop holds is over.
    Placing,
    /// The new solve stands in its place.
    Placed,
    /// The worker has let go of everything.
    Ended,
    /// On the host's thread: the import was told to stop.
    Stopping,
}

/// What a test does at each [`ImportStep`], and what watches the 0.4 folder.
#[doc(hidden)]
#[derive(Clone)]
pub struct ImportWatch {
    pub at: Arc<dyn Fn(ImportStep) + Send + Sync>,
    pub directory: fn() -> Option<Box<dyn DirectoryWatch>>,
}

/// Why a solve is not imported: the contract's code, a short word for the window, and a sentence for the receipt.
#[derive(Clone, Debug)]
struct No {
    code: &'static str,
    why: &'static str,
    /// What of the 0.4 solve was refused, by the converter's name for it.
    item: Option<String>,
    message: String,
}

impl No {
    fn new(code: &'static str, why: &'static str, message: impl ToString) -> No {
        No { code, why, item: None, message: message.to_string() }
    }

    fn stopped() -> No {
        No::new(BY_USER, "stopped", "the import was stopped")
    }

    /// What the present program did not manage, whatever the 0.4 solve holds.
    fn other(message: impl ToString) -> No {
        No::new(FORMAT, "other", message)
    }

    /// A file or folder that could not be written, or not removed.
    fn disk(message: impl ToString) -> No {
        No::new(DISK_FULL, "disk", message)
    }

    /// Tells what stood in the way of the disk, if it is known. The contract has one code for all of it.
    fn because(self, kind: Option<io::ErrorKind>) -> No {
        use io::ErrorKind::*;
        let why = match kind {
            _ if self.why != "disk" => self.why,
            Some(StorageFull | QuotaExceeded) => "full",
            Some(PermissionDenied | ReadOnlyFilesystem) => "denied",
            Some(ResourceBusy) => "held",
            _ => "disk",
        };
        No { why, ..self }
    }

    /// A call of the lifecycle that failed. Its words begin with the code, if it has one.
    fn of((_, message): Failure) -> No {
        let disk = message.starts_with(DISK_FULL);
        let words = message.strip_prefix(DISK_FULL).map_or(message.as_str(), |rest| rest.trim_start_matches(": "));
        if disk {
            No::disk(words)
        } else {
            No::other(words)
        }
    }

    fn published(error: PublishError) -> No {
        match error {
            PublishError::Refused(error) if error.code == BY_USER => No::stopped(),
            PublishError::NotPublished(error) => No::disk(format!("the package was not written: {error}")),
            PublishError::Refused(error) => No::new(error.code, "replay", "the package did not pass its own check"),
            PublishError::UnknownOutcome => No::disk("the package was not written whole"),
        }
    }
}

const RUNNING: u8 = 0;
const STOPPED: u8 = 1;
const PLACING: u8 = 2;

/// What the window's thread and the worker tell each other about one import or look.
#[derive(Default)]
struct Course {
    state: AtomicU8,
    /// The number of the part in [`PARTS`].
    part: AtomicU64,
    /// The commits of the 0.4 solve that the part replays: how many are done, and how many there are, or 0 while that is not
    /// known or the part replays none.
    commits: [AtomicU64; 2],
}

impl Course {
    fn to(&self, from: u8, state: u8) -> bool {
        self.state.compare_exchange(from, state, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    fn stopped(&self) -> bool {
        self.state.load(Ordering::SeqCst) == STOPPED
    }

    fn goes_on(&self) -> Result<(), No> {
        if self.stopped() {
            Err(No::stopped())
        } else {
            Ok(())
        }
    }

    fn json(&self) -> [(&'static str, Value); 4] {
        let part = self.part.load(Ordering::Relaxed) as usize;
        let [done, total] = [0, 1].map(|at| self.commits[at].load(Ordering::Relaxed) as i64);
        let commits = json::object([("done", Value::Int(done)), ("total", Value::Int(total))]);
        [
            ("part", text(PARTS[part])),
            ("done", Value::Int(part as i64)),
            ("total", Value::Int(PARTS.len() as i64)),
            ("commits", if total > 0 { commits } else { Value::Null }),
        ]
    }
}

/// What the worker is asked, a look or an import.
struct Order {
    source: PathBuf,
    kernel: Arc<Kernel>,
    course: Arc<Course>,
    watch: Option<ImportWatch>,
}

/// The new solve that an import makes. Of the open solve it has the preferences and nothing else.
struct Target {
    place: PathBuf,
    session: String,
    menu: PathBuf,
    preferences: Option<Value>,
    again: bool,
}

impl Order {
    fn at(&self, step: ImportStep) {
        self.watch.iter().for_each(|watch| (watch.at)(step));
    }

    fn part(&self, name: &str) -> Result<(), No> {
        let part = PARTS.iter().position(|part| *part == name).unwrap_or(0);
        self.course.part.store(part as u64, Ordering::Relaxed);
        self.course.commits.iter().for_each(|commits| commits.store(0, Ordering::Relaxed));
        self.course.goes_on()
    }

    fn step(&self, step: ImportStep) -> Result<(), No> {
        self.at(step);
        self.course.goes_on()
    }
}

/// The kernel's replay, which counts the commits for the window and ends when the import is stopped.
struct Counted<'a>(KernelReplay, &'a Order);

impl Replay for Counted<'_> {
    fn model_id(&self) -> &str {
        self.0.model_id()
    }
    fn expand_recipe(&self, recipe: &Json) -> Result<Vec<i32>, Refused> {
        self.1.course.goes_on().map_err(|_| Refused::new(BY_USER))?;
        self.0.expand_recipe(recipe)
    }
    fn replay_from(&self, labels: Option<&[i32]>, events: &[&[i32]]) -> Result<ReplayedPath, Refused> {
        let [done, _] = &self.1.course.commits;
        let before = done.load(Ordering::Relaxed);
        let replayed = self.0.replay_while(labels, events, &mut |now| {
            done.store(before + now as u64, Ordering::Relaxed);
            self.1.step(ImportStep::Replaying).map_err(|_| Refused::new(BY_USER))
        })?;
        done.store(before + events.len() as u64, Ordering::Relaxed);
        Ok(replayed)
    }
    fn begins(&self, events: usize) {
        let (part, [_, total]) = (&self.1.course.part, &self.1.course.commits);
        // A publication reads its package before it writes and again behind it.
        let reads = if PARTS[part.load(Ordering::Relaxed) as usize] == "publish" { 2 } else { 1 };
        total.store(events as u64 * reads, Ordering::Relaxed);
    }
    fn collateral(&self, recipe: &Json) -> Result<Option<Collateral>, Refused> {
        self.0.collateral(recipe)
    }
}

/// What the stage tells besides its refusal.
#[derive(Default)]
struct Seen {
    unstaged: Option<No>,
}

fn uncopied(error: &io::Error) -> No {
    let words = format!("the temporary copy of the 0.4 solve was not written: {error}");
    No::disk(words).because(Some(fault::kind(error)))
}

impl Hooks for Seen {
    fn at(&mut self, _: Barrier) {}
    fn unstaged(&mut self, error: &io::Error) {
        self.unstaged = Some(uncopied(error));
    }
}

/// A 0.4 solve that is converted and not yet published.
struct Ready {
    built: Built,
    report: Report,
    created: String,
}

/// Copies the 0.4 solve in `folder` under its lock and converts the copy. Nothing of either is on the disk afterwards, and
/// the copy only until it is read.
fn convert(order: &Order, folder: &Path, replay: &Counted) -> Result<Ready, No> {
    const UNVERIFIED: &str = pipeline::SOURCE_UNVERIFIED;
    order.part("copy")?;
    let open = order.watch.as_ref().map_or(directory_watch as fn() -> _, |watch| watch.directory);
    let mut watch =
        open().ok_or_else(|| No::new(UNVERIFIED, "unwatched", "this system cannot watch the 0.4 folder"))?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(No::other)?;
    let created = pipeline::created_utc(now).ok_or_else(|| No::other("the clock gives no time for the package"))?;
    let temporary = Temporary::new(&std::env::temp_dir(), folder, now).map_err(|error| uncopied(&error))?;
    let request = SourceRequest { folder: folder.to_owned(), staging: temporary.copy(), logs: Vec::new() };
    let (mut seen, mut unlike) = (Seen::default(), None);
    let staged = source::stage(&request, &mut *watch, &mut seen, &mut |database, wal| {
        // The copy stands and the source is still locked: the first moment at which a stop loses nothing.
        let check = || {
            order.step(ImportStep::Copied)?;
            pipeline::model_check(database, wal, replay.model_id()).map_err(|error| {
                let (why, message) = match pipeline::unlike(database, wal) {
                    Unlike::Foreign => ("foreign", "the file is no 0.4 solve"),
                    Unlike::Damaged => ("damaged", "the 0.4 file is damaged"),
                    Unlike::Torn => ("damaged", pipeline::TORN),
                    Unlike::Model => ("model", "the 0.4 solve is of another model"),
                };
                No::new(error.code, why, message)
            })
        };
        // A panic is caught in here, so that the stage takes its copy back.
        sound(check).map_err(|no| {
            let refusal = pipeline::refusal(no.code, &no.message);
            unlike = Some(no);
            refusal
        })
    });
    let staged = staged.map_err(|error| match (seen.unstaged.take(), unlike) {
        (Some(no), _) => no,
        (_, Some(no)) if no.code == error.code => no,
        _ if error.code == FORMAT => No::new(error.code, "foreign", error.reason),
        _ if error.code == UNVERIFIED => No::new(error.code, "changed", error.reason),
        // 0.4 makes its lock file with the solve and never removes it.
        _ if !folder.join("engine.lock").is_file() => No::new(error.code, "unlocked", error.reason),
        _ => No::new(error.code, "locked", error.reason),
    });
    // The bytes of the copy are here, and the files go before anything takes long.
    let gone = temporary.remove().map_err(|error| {
        let words = format!("a temporary copy of the 0.4 solve stays in `{}`: {error}", request.staging.display());
        No::disk(words).because(Some(fault::kind(&error)))
    });
    let staged = match (staged, gone) {
        (Err(no), Err(stays)) => return Err(No { message: format!("{}; {}", no.message, stays.message), ..no }),
        (staged, gone) => {
            let staged = staged?;
            gone?;
            staged
        }
    };

    order.part("convert")?;
    let mut report = Report::new(Options { raw_copy: true, include_logs: false });
    let built = pipeline::build_package(&staged, replay, &created, &mut report);
    order.course.goes_on()?;
    let built = built.map_err(|error| {
        let refused = report.outcomes.iter().find(|outcome| outcome.status == "refused");
        let why = match error.code {
            SIZE => "size",
            c600_migrate::package::CHECKPOINT_REPLAY => "replay",
            _ if refused.is_some_and(|outcome| outcome.item == "schema") => "damaged",
            _ => "item",
        };
        let message = refused.map_or(error.reason, |outcome| outcome.reason.to_owned());
        No { item: refused.map(|outcome| outcome.item.clone()), ..No::new(error.code, why, message) }
    })?;
    order.step(ImportStep::Packed)?;
    Ok(Ready { built, report, created })
}

/// Where an imported solve came from; none for a folder that holds none, or does not read.
fn origin(folder: &Path) -> Option<Origin> {
    fresh::there(&folder.join(POINTER)).ok().filter(|there| *there)?;
    let disk = c600_session::command_store::SessionDisk::read_only(folder).ok()?;
    pipeline::origin(&mut Publisher::new(disk)).ok().flatten()
}

/// The imports among the user's solves, and among the folders beside `place`, that were made of the same 0.4 solve: of the
/// same bytes, or at the same position, unless that is the solved one, which every solve has once.
fn same(order: &Order, built: &Built, place: Option<&Path>) -> Vec<PathBuf> {
    let head = sha256_hex(&built.head_labels);
    let solved = head == order.kernel.solved().digest();
    let mut found = BTreeSet::new();
    let folders = [sessions_root().ok(), place.and_then(Path::parent).map(Path::to_owned)];
    for folder in folders.into_iter().flatten().collect::<BTreeSet<_>>() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            // A solve that is still being built is none yet, this import's own one included.
            let of = origin(&entry.path())
                .filter(|_| fresh::is_unfinished(&entry.path()).is_ok_and(|unfinished| !unfinished));
            if of.is_some_and(|of| of.source_sha256 == built.source_sha256 || (!solved && of.head == head)) {
                found.insert(entry.path());
            }
        }
    }
    found.into_iter().collect()
}

/// What becomes of everything that the converter named: `solve`, the new solve has it; `record`, its record keeps it in a
/// form that 1.0 reads; `copy`, only the copy of the 0.4 file in that record does.
fn items(ready: &Ready) -> Value {
    let mut all: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    for outcome in &ready.report.outcomes {
        let (family, name) = outcome.item.split_once(':').unwrap_or((&outcome.item, ""));
        let kept = match (family, outcome.status) {
            // How the package was made, and nothing of the solve.
            ("raw_copy" | "logs", _) => continue,
            ("head" | "protection", "converted") => "solve",
            // The sum of the named ones, or that there was none.
            (_, "converted") if name.is_empty() && family != "recipes" => continue,
            (_, "converted") => "record",
            _ => "copy",
        };
        let names = all.entry((family, kept)).or_default();
        names.extend((!name.is_empty()).then_some(name));
    }
    for item in &ready.built.unmapped {
        let (family, name) = item.split_once([':', '.']).unwrap_or((item, ""));
        all.entry((family, "copy")).or_default().extend((!name.is_empty()).then_some(name));
    }
    let row = |((family, kept), names): ((&str, &str), BTreeSet<&str>)| {
        let names = names.into_iter().map(text).collect();
        json::object([("item", text(family)), ("kept", text(kept)), ("names", Value::Array(names))])
    };
    Value::Array(all.into_iter().map(row).collect())
}

/// One 0.4 solve as the answers tell it.
fn told(folder: &Path, ready: Result<(&Ready, &[PathBuf]), &No>) -> Value {
    let folders = |all: &[PathBuf]| Value::Array(all.iter().map(|one| text(&one.to_string_lossy())).collect());
    let (built, no) = (ready.ok().map(|(ready, _)| &ready.built), ready.err());
    let orbits = |built: &Built| Value::Array(built.protected.iter().map(|orbit| Value::Int(*orbit)).collect());
    json::object([
        ("folder", text(&folder.to_string_lossy())),
        ("code", no.map_or(Value::Null, |no| text(no.code))),
        ("why", no.map_or(Value::Null, |no| text(no.why))),
        ("item", no.and_then(|no| no.item.as_deref()).map_or(Value::Null, text)),
        ("head", built.map_or(Value::Null, |built| text(&sha256_hex(&built.head_labels)))),
        ("commits", built.map_or(Value::Null, |built| Value::Int(built.head_events as i64))),
        ("turns", built.map_or(Value::Null, |built| Value::Int(built.head_turns as i64))),
        ("protected", built.map_or(Value::Null, orbits)),
        ("items", ready.map_or(Value::Array(Vec::new()), |(ready, _)| items(ready))),
        ("same", ready.map_or(Value::Array(Vec::new()), |(_, same)| folders(same))),
    ])
}

/// The 0.4 session folders that `chosen` stands for: its own, that of its database, or those one level below it.
fn found(chosen: &Path) -> (&'static str, Vec<PathBuf>, bool) {
    let session = |folder: &Path| folder.join(DATABASE).is_file();
    if session(chosen) {
        return ("solve", vec![chosen.to_owned()], false);
    }
    if chosen.is_file() {
        let named = chosen.file_name().is_some_and(|name| name.eq_ignore_ascii_case(DATABASE));
        return match chosen.parent().filter(|_| named) {
            Some(folder) => ("solve", vec![folder.to_owned()], false),
            None => ("none", Vec::new(), false),
        };
    }
    let entries = fs::read_dir(chosen).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut solves: Vec<_> = entries.filter(|folder| session(folder)).collect();
    solves.sort();
    let more = solves.len() > SOLVES;
    solves.truncate(SOLVES);
    (if solves.is_empty() { "none" } else { "folder" }, solves, more)
}

fn object<'a>(fields: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

/// What a look tells: `kind` as [`found`] gives it, and each solve as [`told`] does.
fn seen(kind: &str, solves: Vec<Value>, more: bool) -> Value {
    json::object([("kind", text(kind)), ("solves", Value::Array(solves)), ("more", Value::Bool(more))])
}

/// `work`, whose panic is a refusal like another one.
fn sound<T>(work: impl FnOnce() -> Result<T, No>) -> Result<T, No> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(No::other("the import panicked")))
}

/// The look at what the solver chose, which only a stop refuses.
fn look(order: &Order, replay: &Counted) -> Result<Value, No> {
    order.step(ImportStep::Began)?;
    let (kind, solves, more) = found(&order.source);
    let mut all = Vec::new();
    for folder in solves {
        let ready = sound(|| convert(order, &folder, replay));
        order.course.goes_on()?;
        all.push(match &ready {
            Ok(ready) => told(&folder, Ok((ready, &same(order, &ready.built, None)))),
            Err(no) => told(&folder, Err(no)),
        });
    }
    Ok(seen(kind, all, more))
}

/// The disk of the folder that a new solve is built in, for a publication: the one line of the pointer makes its file.
struct Pointed(Box<dyn Disk>);

impl Disk for Pointed {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.0.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        match name == POINTER && self.0.read(name)?.is_none() {
            true => self.0.create(name, bytes),
            false => self.0.append(name, bytes),
        }
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.0.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.0.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.0.sync(name)
    }
    fn lock(&mut self) -> io::Result<()> {
        self.0.lock()
    }
}

/// A solve that stands in its place.
struct Placed {
    origin: Origin,
    /// Why it is not certain that its name there is durable.
    unsynced: Option<String>,
}

fn again() -> No {
    No::new(CONFIRMATION_REQUIRED, "again", "this 0.4 solve was imported already")
}

/// The import, with the 0.4 solve as far as it was read.
fn import(order: &Order, ground: &mut Ground, replay: &Counted, target: &Target) -> (Value, Result<Placed, No>) {
    let (kind, solves, _) = found(&order.source);
    let folder = solves.into_iter().next().filter(|_| kind == "solve");
    let read = || {
        order.step(ImportStep::Began)?;
        let folder = folder.as_deref().ok_or_else(|| No::new(FORMAT, "none", "there is no 0.4 solve"))?;
        convert(order, folder, replay)
    };
    let ready = match sound(read) {
        Ok(ready) => ready,
        Err(no) => return (told(folder.as_ref().unwrap_or(&order.source), Err(&no)), Err(no)),
    };
    let mut same = same(order, &ready.built, target.place.parent());
    let end = match same.is_empty() || target.again {
        true => sound(|| make(order, ground, replay, target, &ready, &mut same)),
        false => Err(again()),
    };
    (told(folder.as_ref().unwrap_or(&order.source), Ok((&ready, &same))), end)
}

/// A folder or file of the new solve that was not made: for its place, or for what stood in the way of the disk.
fn unmade(place: &Path, kind: Option<io::ErrorKind>, why: impl ToString) -> No {
    use io::ErrorKind::{NotFound, PermissionDenied, ResourceBusy};
    let admitted = || c600_session::admission::solve(place).is_ok();
    let (free, kind) = match fs::read_dir(place).map_err(|error| fault::kind(&error)) {
        Ok(mut names) => (names.next().is_none() && admitted(), kind),
        Err(NotFound) => (admitted(), kind),
        // Nobody can say what is in it.
        Err(shut @ (PermissionDenied | ResourceBusy)) => (true, Some(shut)),
        Err(_) => (false, kind),
    };
    if free {
        No::disk(why).because(kind)
    } else {
        No::new(SESSION_EXISTS, "place", why)
    }
}

/// Makes the new solve beside its place and gives it its name there. Nothing is left of one that got none.
fn make(
    order: &Order,
    ground: &mut Ground,
    replay: &Counted,
    target: &Target,
    ready: &Ready,
    same: &mut Vec<PathBuf>,
) -> Result<Placed, No> {
    order.part("publish")?;
    let place = &target.place;
    let fresh =
        Fresh::start(place, research::SOLVE).map_err(|error| unmade(place, Some(fault::kind(&error)), error))?;
    let fault = fresh.fault();
    let filled = fill(order, ground, replay, target, ready, &fresh).and_then(|origin| {
        order.part("place")?;
        order.step(ImportStep::Made)?;
        // Another window may have imported the same solve since the first look.
        *same = self::same(order, &ready.built, place.parent());
        if same.is_empty() || target.again {
            Ok(origin)
        } else {
            Err(again())
        }
    });
    let origin = match filled {
        Ok(origin) => origin,
        Err(no) => return Err(No { message: fresh.fail(&no.message), ..no.because(fault.kind()) }),
    };
    let placed = fresh.publish(|| {
        if !order.course.to(RUNNING, PLACING) {
            return Err(io::Error::other(No::stopped().message));
        }
        order.at(ImportStep::Placing);
        Ok(())
    });
    let unsynced = match placed {
        Ok(_) => None,
        Err(NotOpen::Published(why)) => Some(why),
        Err(NotOpen::Uncertain(why)) => return Err(No::new(UNKNOWN_OUTCOME, "unknown", why)),
        Err(NotOpen::Refused(why)) if order.course.stopped() => return Err(No { message: why, ..No::stopped() }),
        Err(NotOpen::Refused(why)) => return Err(unmade(place, fault.kind(), why)),
    };
    order.at(ImportStep::Placed);
    Ok(Placed { origin, unsynced })
}

/// Makes everything of the new solve in `fresh`, and opens it there once as every solve is opened. No layer and no disk
/// of it is left at the end.
fn fill(
    order: &Order,
    ground: &mut Ground,
    replay: &Counted,
    target: &Target,
    ready: &Ready,
    fresh: &Fresh,
) -> Result<Origin, No> {
    let (kernel, built) = (&order.kernel, &ready.built);
    let stored = |error| No::of(store_error(error));
    // The journal's store makes the folder of the objects, which the publication shares.
    let store = JournalStore::fresh(fresh).map_err(stored)?;
    let mut publisher = Publisher::new(Pointed(fresh.disk()));
    let generation = pipeline::generation_id(&ready.created, &sha256_hex(&built.bytes));
    publish(&mut publisher, &generation, &built.bytes, replay).map_err(No::published)?;
    order.step(ImportStep::Published)?;

    order.part("build")?;
    // The labels are checked against the published checkpoint.
    let head = publisher.imported_head(kernel, &|_| Ok(built.head_labels.clone())).map_err(No::published)?;
    let head = head.ok_or_else(|| No::other("the publication has no head"))?;
    let orbits = pipeline::imported_protection(&mut publisher, &head).map_err(No::published)?;
    let origin = pipeline::origin(&mut publisher).map_err(No::published)?;
    let origin = origin.ok_or_else(|| No::other("the publication does not say where it came from"))?;
    drop(publisher);

    let exact = ground.exact().map_err(No::of)?;
    let menu = checked_menu(exact, &target.menu, &ground.gate().map_err(No::of)?).map_err(No::other)?;
    let launch = secret(&fresh.path()).map_err(No::other)?;
    let protected = kernel.protected_set(&orbits).map_err(|error| No::other(error.message))?;
    let layer =
        CommandLayer::new(kernel.clone(), Table::h08(), launch, store, &target.session, head.state.clone(), protected);
    if let Some(error) = layer.recovery() {
        // The start was not written. Whether it was, which the layer cannot say, is nothing here: the folder goes.
        return Err(No::disk(&error.detail));
    }
    let mut inventory = empty_inventory();
    if let (Value::Object(fields), Some(preferences)) = (&mut inventory, &target.preferences) {
        fields.insert("preferences".into(), preferences.clone());
    }
    let solve = (target.session.as_str(), layer.revision().identity.as_str());
    let workspace = workspace_of(solve, (&menu.identity, &menu.order), inventory).map_err(No::of)?;
    fresh.file(INVENTORY, workspace.canonical().as_bytes()).map_err(No::disk)?;
    fresh.file(NOTES, &layer.store().held_notes()).map_err(No::disk)?;
    drop(layer);

    order.course.goes_on()?;
    let mut opened = prepare(ground, &fresh.path(), &target.menu, fresh.view(""), false).map_err(No::of)?;
    let basis = opened.turns.layer().map_err(No::other)?.locked_orbits().to_vec();
    let digest = opened.head.digest();
    if digest != head.state.digest() || digest != origin.head || !basis.iter().map(|at| *at as i64).eq(orbits) {
        return Err(No::other("the new solve does not open as the 0.4 solve stood"));
    }
    Ok(origin)
}

struct Job {
    order: Order,
    /// `None` for a look.
    target: Option<(Target, Ground)>,
}

/// What came of a job.
enum Done {
    Looked(Arc<Course>, Value),
    Imported(Value, Result<Placed, No>),
}

fn compute(Job { order, target }: Job) -> Done {
    // What an import left that was killed: a whole copy of somebody's solve.
    pipeline::sweep(&std::env::temp_dir());
    let replay = Counted(KernelReplay::new(order.kernel.clone()), &order);
    let done = match target {
        None => {
            // Nobody reads the look of a stop.
            let looked = sound(|| look(&order, &replay)).unwrap_or_else(|_| seen("none", Vec::new(), false));
            Done::Looked(order.course.clone(), looked)
        }
        Some((target, mut ground)) => {
            let (solve, end) = import(&order, &mut ground, &replay, &target);
            Done::Imported(solve, end)
        }
    };
    order.at(ImportStep::Ended);
    done
}

/// The newest look.
struct Look {
    source: String,
    course: Arc<Course>,
    seen: Option<Value>,
}

/// The import that has a number and no receipt yet.
struct Now {
    job: u64,
    source: String,
    place: PathBuf,
    course: Arc<Course>,
    /// The import, for the record of the run: work of no solve, as it outlives the one that is open.
    work: Work,
}

/// The looks and imports of one handle.
#[derive(Default)]
pub(crate) struct Imports {
    worker: Option<Worker<Job, Done>>,
    /// Jobs that no thread took, computed where they stood.
    here: Vec<Done>,
    look: Option<Look>,
    now: Option<Now>,
    /// The newest import that ended, as [`m6h_import_state`] tells it.
    ended: Option<Value>,
    issued: u64,
    watch: Option<ImportWatch>,
}

impl Drop for Imports {
    /// Stops the worker, which the end of its handle waits for.
    fn drop(&mut self) {
        self.forget_look();
        let stopped = self.stop();
        if let Some(now) = &mut self.now {
            std::mem::take(&mut now.work).end(if stopped { Fate::Cancelled } else { Fate::Unknown });
        }
    }
}

impl Imports {
    pub(crate) fn job(&self) -> Option<JobRow> {
        let now = self.now.as_ref().filter(|now| !now.course.stopped())?;
        Some(JobRow {
            owner: M6H_JOB_IMPORT,
            job: now.job,
            command: format!("import/{}", now.job),
            request: String::new(),
            row: None,
            running: true,
            progress: Some((now.course.part.load(Ordering::Relaxed), PARTS.len() as u64)),
        })
    }

    fn stopping(&self) {
        self.watch.iter().for_each(|watch| (watch.at)(ImportStep::Stopping));
    }

    /// Whether the import that runs, if there is one, ends without a solve.
    pub(crate) fn stop(&self) -> bool {
        let Some(now) = &self.now else { return false };
        let stopped = now.course.to(RUNNING, STOPPED) || now.course.stopped();
        if stopped {
            self.stopping();
        }
        stopped
    }

    fn forget_look(&mut self) {
        if let Some(look) = self.look.take().filter(|look| look.seen.is_none()) {
            look.course.to(RUNNING, STOPPED);
            self.stopping();
        }
    }

    fn submit(&mut self, job: Job) {
        if self.worker.is_none() {
            self.worker = Worker::start("c600-shell-import", compute);
        }
        let left = match &self.worker {
            Some(worker) => worker.submit(job).err(),
            None => Some(job),
        };
        self.here.extend(left.map(compute));
    }

    /// What the worker finished next. A thread that ended with its job answers for it, and the next job starts another.
    fn next(&mut self) -> Option<Done> {
        if let Some(worker) = &self.worker {
            match worker.done.try_recv() {
                Ok(done) => return Some(done),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    let words = "the thread of the import ended";
                    // Before the last moment of a stop, everything that it made went with it.
                    let placing = |now: &Now| now.course.state.load(Ordering::SeqCst) == PLACING;
                    let why = match self.now.as_ref().is_some_and(placing) {
                        true => No::new(UNKNOWN_OUTCOME, "unknown", words),
                        false => No::other(words),
                    };
                    return Some(match (&self.now, &self.look) {
                        (Some(now), _) => Done::Imported(told(Path::new(&now.source), Err(&why)), Err(why)),
                        (None, Some(look)) if look.seen.is_none() => {
                            let solve = told(Path::new(&look.source), Err(&why));
                            Done::Looked(look.course.clone(), seen("solve", vec![solve], false))
                        }
                        _ => return None,
                    });
                }
            }
        }
        self.here.pop()
    }

    fn json(&self) -> Value {
        let look = self.look.as_ref().map_or(Value::Null, |look| {
            let state = if look.seen.is_some() { "ready" } else { "running" };
            let mut all = vec![("source", text(&look.source)), ("state", text(state))];
            match &look.seen {
                Some(Value::Object(seen)) => {
                    all.extend(seen.iter().map(|(name, value)| (name.as_str(), value.clone())))
                }
                _ => all.extend(look.course.json()),
            }
            object(all)
        });
        let now = self.now.as_ref().map(|now| {
            let state = if now.course.stopped() { "stopping" } else { "running" };
            let mut all =
                vec![("job", Value::Int(now.job as i64)), ("source", text(&now.source)), ("state", text(state))];
            all.extend(now.course.json());
            object(all)
        });
        let import = now.or_else(|| self.ended.clone()).unwrap_or(Value::Null);
        json::object([("version", Value::Int(VERSION)), ("look", look), ("import", import)])
    }
}

impl ShellHost {
    /// Calls `watch` at every step of the worker that imports, so that a test can hold it there.
    #[doc(hidden)]
    pub fn watch_imports(&mut self, watch: ImportWatch) {
        self.imports.watch = Some(watch);
    }

    /// Takes in what the worker finished, if anything.
    pub(crate) fn land_import(&mut self) {
        // The receipt names the open solve's position, which a key batch in flight holds.
        while !self.keys.flying() {
            match self.imports.next() {
                None => return,
                Some(Done::Looked(course, seen)) => {
                    let look = self.imports.look.as_mut().filter(|look| Arc::ptr_eq(&look.course, &course));
                    look.into_iter().for_each(|look| look.seen = Some(seen.clone()));
                }
                Some(Done::Imported(solve, end)) => self.end_import(solve, end),
            }
        }
    }

    /// The import has ended: its one receipt, and what [`m6h_import_state`] tells from now on.
    fn end_import(&mut self, solve: Value, end: Result<Placed, No>) {
        let Some(Now { job, source, place, course, work }) = self.imports.now.take() else { return };
        // A stop that held is the end of the import, whatever else went wrong on the way out.
        let end = end.map_err(|no| match course.stopped() && no.code != BY_USER {
            true => No { message: format!("{}; {}", No::stopped().message, no.message), ..No::stopped() },
            false => no,
        });
        let (outcome, fate, state) = match &end {
            Ok(_) => (Outcome::NoEffect, Fate::Completed, "made"),
            Err(no) if no.code == BY_USER => (Outcome::Cancelled, Fate::Cancelled, "cancelled"),
            Err(no) if no.code == UNKNOWN_OUTCOME => (Outcome::Unknown, Fate::Unknown, "unknown"),
            Err(_) => (Outcome::Refused, Fate::Refused, "refused"),
        };
        work.end(fate);
        let (placed, no) = (end.as_ref().ok(), end.as_ref().err());
        let (code, message) = match &end {
            Ok(placed) => (None, placed.unsynced.clone()),
            Err(no) => (Some(no.code), Some(no.message.clone())),
        };
        let why = no.map(|no| no.why).or(message.as_ref().map(|_| "unsynced"));
        let or = |text: Option<&str>| text.map_or(Value::Null, self::text);
        // Of an import whose end is not known, the folder is the place to look at.
        let folder = no.is_none_or(|no| no.code == UNKNOWN_OUTCOME).then(|| place.to_string_lossy());
        let origin = placed.map(|Placed { origin, .. }| {
            json::object([
                ("generation", text(&origin.generation)),
                ("package", text(&origin.package_sha256)),
                ("source", text(&origin.source_sha256)),
                ("head", text(&origin.head)),
            ])
        });
        self.imports.ended = Some(json::object([
            ("job", Value::Int(job as i64)),
            ("source", text(&source)),
            ("state", text(state)),
            ("session", or(folder.as_deref())),
            ("code", or(code)),
            ("why", or(why)),
            ("origin", origin.unwrap_or(Value::Null)),
            ("solve", solve),
        ]));

        let open = self.known().map(|known| known.position);
        let at = open.or_else(|| self.retired.clone()).unwrap_or_else(|| nowhere(&self.kernel));
        let mut step = Step::session(Some(at.clone()), at);
        let session = folder.as_deref().map(|folder| ("session", text(folder)));
        step.args = object([("source", text(&source))].into_iter().chain(session));
        (step.source, step.job, step.outcome) = (Source::Job, Some(job), outcome);
        (step.code, step.message) = (code.map(str::to_owned), message);
        self.receive(step, self.assigned);
    }

    /// Stops the import. It is too late for one that takes its place already: its receipt tells what came of it.
    pub(crate) fn stop_import(&mut self) -> Option<Refusal> {
        (!self.imports.stop()).then(|| Refusal::new("m6h:job.too_late", "the new solve is taking its place already"))
    }

    fn import_order(&self, source: &str) -> Order {
        let (kernel, watch) = (self.kernel.clone(), self.imports.watch.clone());
        Order { source: PathBuf::from(source), kernel, course: Arc::default(), watch }
    }

    /// Refuses a look and an import while one import runs, and in a measured run, which they would disturb.
    fn may_import(&mut self) -> Result<(), Failure> {
        self.land_import();
        if self.imports.now.is_some() {
            return Err(fail(format!("{LANE_FULL}: a 0.4 solve is being imported: wait for it or stop it first")));
        }
        if self.lifecycle.active.is_none() && self.known().is_some() {
            return Err(fail("a measured run cannot import a solve"));
        }
        Ok(())
    }

    fn look_for_import(&mut self, request: &Value) -> Result<(), Failure> {
        let source = asked(request, &["source"])?;
        if let Some(source) = source {
            self.may_import()?;
            self.imports.forget_look();
            let order = self.import_order(source);
            self.imports.look = Some(Look { source: source.to_owned(), course: order.course.clone(), seen: None });
            self.imports.submit(Job { order, target: None });
        } else {
            self.imports.forget_look();
        }
        Ok(())
    }

    fn start_import(&mut self, request: &Value) -> Result<u64, Failure> {
        let source = asked(request, &["source", "session", "menu", "again"])?;
        let source = source.ok_or_else(|| invalid("an import needs its source"))?;
        let again = match request.get("again") {
            None => false,
            Some(Value::Bool(again)) => *again,
            Some(_) => return Err(invalid("`again` is true or false")),
        };
        self.may_import()?;
        let (session, menu) = (id()?, menu(self, request)?);
        let place = match (request.get("session"), field(request, "session")) {
            (None, _) => sessions_root().map_err(fail)?.join(&session),
            (_, Some(place)) => self.place_of_import(Path::new(place))?,
            _ => return Err(invalid("`session` is the new solve's folder")),
        };
        path_text(&place)?;
        let preferences = self.lifecycle.active.as_ref().and_then(preferences).cloned();
        let target = Target { place: place.clone(), session, menu, preferences, again };
        self.imports.forget_look();
        let order = self.import_order(source);
        self.imports.issued += 1;
        let job = FIRST + self.imports.issued;
        let work = Solve::job(Some(&format!("import/{job}")));
        let (source, course) = (source.to_owned(), order.course.clone());
        self.imports.now = Some(Now { job, source, place, course, work });
        let ground = Ground::apart(self);
        self.imports.submit(Job { order, target: Some((target, ground)) });
        Ok(job)
    }

    /// The folder that the solver named for the new solve, which the worker looks at again.
    fn place_of_import(&self, place: &Path) -> Result<PathBuf, Failure> {
        if !place.is_absolute() {
            return Err(fail("use an absolute session folder"));
        }
        // In the spelling of the open solve's folder, which it is compared with.
        let place = ordinary(fresh::resolved(place).map_err(fail)?)?;
        writable_solve(&place)?;
        let open = self.lifecycle.active.as_ref();
        if open.is_some_and(|open| place.starts_with(&open.folder))
            || place.ancestors().any(|folder| folder.join(DATABASE).exists())
        {
            return Err(fail(format!("{SESSION_EXISTS}: choose a separate session folder")));
        }
        Ok(place)
    }
}

/// The source that a request names, if it is an object of these fields.
fn asked<'a>(request: &'a Value, fields: &[&str]) -> Result<Option<&'a str>, Failure> {
    let Value::Object(all) = request else { return Err(invalid("expected an object")) };
    if let Some(other) = all.keys().find(|name| !fields.contains(&name.as_str())) {
        return Err(invalid(format!("`{other}` is no field of this request")));
    }
    match (request.get("source"), field(request, "source")) {
        (None, _) => Ok(None),
        (_, Some(source)) if Path::new(source).is_absolute() => Ok(Some(source)),
        _ => Err(invalid("`source` is an absolute path")),
    }
}

unsafe fn request(request: *const u8, len: usize) -> Result<Value, Failure> {
    // SAFETY: the caller's contract.
    let words = unsafe { utf8(request, len, "import request") }?;
    json::parse(words.as_bytes()).map_err(|_| invalid("expected an import request"))
}

/// Begins a look at `{"source": path}`, a file or a folder, in place of the look before it; `{}` ends that one and forgets
/// it. The look runs on the worker, changes nothing on the disk, and stands in [`m6h_import_state`].
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_look(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    unsafe { with_host(handle, |shell| shell.look_for_import(&self::request(request, len)?)) }
}

/// Begins the import `{"source": path, "session"?: folder, "menu"?: file, "again"?: bool}` on the worker, and writes its
/// number: a job of the owner [`M6H_JOB_IMPORT`], which `m6h_job_cancel` stops and which ends in one receipt. Without
/// `session` the new solve gets a folder of its own in the user's folder of solves; without `menu` it has the open solve's
/// twist menu. A 0.4 solve that was imported already needs `"again": true`. A request that is refused here has the number 0
/// and no receipt.
///
/// # Safety
/// The handle is live and exclusive. The request points to len readable bytes and `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_start(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    unsafe {
        out_job.write(0);
        with_host(handle, |shell| {
            out_job.write(shell.start_import(&self::request(request, len)?)?);
            Ok(())
        })
    }
}

/// The look and the import, running or ended, as `{"version", "look", "import"}` for [`crate::m6h_answer`]; null for one
/// that there is not.
///
/// # Safety
/// The handle is live and exclusive.
#[no_mangle]
pub unsafe extern "C" fn m6h_import_state(handle: *mut ShellHost) -> i32 {
    unsafe {
        with_host(handle, |shell| {
            shell.land_import();
            shell.answer = shell.imports.json().canonical();
            Ok(())
        })
    }
}
