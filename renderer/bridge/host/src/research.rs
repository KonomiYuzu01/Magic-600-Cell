//! The research session (K2's package P8): a separate session with the research profile in the same process.
//!
//! - The session owns its own [`JournalStore`] on its own disk in the folder the caller names (P2 owns lifecycle folder
//!   placement later), its own [`CommandLayer`] with [`Profile::Research`], [`panel::table`], its own per-launch
//!   [`Secret`], [`Shell`], [`Grant`], [`panel::Host`], and off-thread worker. Nothing of it crosses to or from the
//!   solver's session (`ShellHost::turns`, its keys, tokens, words, previews, jobs or receipts).
//! - [`panel::Host::serve`]'s profile check (`Profile::Research`) is not relaxed: reopening a solving session folder
//!   here is refused with `LG3:capability.grant_mismatch`, and so is a folder inside another session's. The solver's
//!   session refuses a research one the same way; [`c600_session::admission`] decides both.
//! - A new session of either kind is built beside its folder and published in one step ([`c600_session::fresh`]); then
//!   it is opened as an existing one is. It is published, and an existing one is written ([`Held`]), only once no cancel
//!   can win any more.
//! - The built rows ([`panel::ROWS`]) run off the frame thread as jobs with
//!   cooperative cancellation; earlier valid results stay until a newer run completes. Each answer carries its command
//!   revision and research-data digest, and is marked stale whenever either moves. Rows that are not built say so
//!   plainly; solving and Jumble rows are refused here so research stays apart from solving Jumble.
//! - The solver's own claims need no function of their own: `research.claim.make` and `research.claim.edit` write one,
//!   and `research.claims` reads them. A picture of one is granted with [`m6h_research_grant_read`] under the name
//!   `picture/<sha256>` before the row that names it is invoked.
//! - `research.obligation.export` is routed as built and is not extended; no label is added here.
//!
//! The host calls [`pump`] wherever it polls ([`crate::m6h_pump`], [`crate::m6h_frame`]), and folds [`jobs`],
//! [`results`] and [`cancel`] into the shell's one list of jobs ([`crate::results`]) under the owner
//! [`M6H_JOB_RESEARCH`].

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{
    atomic::{AtomicU64, AtomicU8, Ordering},
    Arc, Mutex, MutexGuard, OnceLock, PoisonError,
};
use std::thread::JoinHandle;

use c600_command::{
    code as cmd_code, CancelReason, CommandLayer, Profile, ProgramJob, Receipt, Revision, Secret, Shell, Status,
    JOB_STOP_ROW,
};
use c600_kernel::json::{self, Value};
use c600_research::panel::files;
use c600_research::panel::{self, Grant, Host, Loaded, Read, ANSWERS, D2, H08_ROWS, ROWS};
use c600_research::Cancel;
use c600_session::admission::{self, first_frame, MARKER};
use c600_session::command_store::SessionDisk;
use c600_session::disk::Disk;
use c600_session::persist::codec::Json as Fp5;
use c600_session::{Built, Fresh, JournalStore, NotOpen, Rules};

use crate::results::{JobRow, Refusal, ResultRow, M6H_JOB_RESEARCH, RESULTS, RESULTS_VERSION, VALUES};
use crate::{
    lifecycle, overlay, utf8, with_host, Failure, ShellHost, WorkerWatch, M6H_E_HOST, M6H_E_INVALID_ARGUMENT,
    M6H_E_SESSION,
};

const RESEARCH_SUBDIR: &str = "research";
const JOURNAL: &str = "journal";
const WORKER_STOPPED: &str = "m6h:research.worker_stopped";
const JOB_NOT_LIVE: &str = "m6h:job.not_live";
const JOB_PUBLISHING: &str = "m6h:job.publishing";
const TOO_LATE: &str = "m6h:job.too_late";
const JOB_UNCERTAIN: &str = "m6h:job.uncertain";
const OPEN_UNCERTAIN: &str = "m6h:research.open_uncertain";
const GRANT_MISMATCH: &str = "LG3:capability.grant_mismatch";

type Layer = CommandLayer<JournalStore>;
type Shared = Arc<Mutex<Layer>>;

// Each opening gets a new block, disjoint from the small solve IDs and exact in JSON.
static NEXT_OPEN: AtomicU64 = AtomicU64::new(1 << 16);

/// An ID from the operating system's random source, never a launch secret.
fn new_identity() -> Result<String, Failure> {
    Ok(format!("research-{}", &lifecycle::id()?[..32]))
}

/// Check the checksum and profile of the very first frame while holding the lock
/// that JournalStore::open will retain. No settlement, object load or epoch yet.
pub(crate) fn checked_session(disk: &mut dyn Disk, expected: Profile) -> Result<String, Failure> {
    disk.lock().map_err(|e| match e.kind() {
        io::ErrorKind::WouldBlock => (M6H_E_SESSION, format!("{}: {e}", c600_session::code::SESSION_LOCKED)),
        _ => (M6H_E_SESSION, e.to_string()),
    })?;
    let journal = disk.read(JOURNAL).map_err(|e| (M6H_E_SESSION, e.to_string()))?.unwrap_or_default();
    match first_frame(&journal) {
        None => Err((M6H_E_SESSION, "invalid command session first frame".to_owned())),
        Some((session, profile)) if profile == expected => Ok(session),
        Some(_) => Err((M6H_E_HOST, format!("{GRANT_MISMATCH}: the session has another profile"))),
    }
}

/// Refuses a session on `disk` that is not a solving one, with nothing written.
pub(crate) fn check_solving(disk: &mut dyn Disk) -> Result<(), String> {
    checked_session(disk, Profile::Solving).map(drop).map_err(|(_, why)| format!("the journal: {why}"))
}

/// What the solver's sessions and the copies of one ask of their place.
pub(crate) const SOLVE: Rules = Rules { admit: admission::solve, single: native::check };
const RESEARCH: Rules = Rules { admit: admission::research, single: native::check };

/// The solve in `folder` under its lock, and nothing created.
pub(crate) fn existing(folder: &Path) -> Result<SessionDisk, c600_command::Error> {
    SessionDisk::existing_with(folder, SOLVE)
}

/// An existing session's disk while it opens. Until [`Held::commit`] every write stays in memory, so an opening that
/// fails or is cancelled before it has changed nothing; afterwards every call goes to the disk.
#[derive(Clone)]
struct Held(Arc<Mutex<HeldDisk>>);

struct HeldDisk {
    /// None after a commit that failed.
    disk: Option<Box<dyn Disk>>,
    /// The files written so far, whole; none once they are on disk.
    files: Option<BTreeMap<String, Vec<u8>>>,
}

impl Held {
    fn new(disk: Box<dyn Disk>) -> Held {
        Held(Arc::new(Mutex::new(HeldDisk { disk: Some(disk), files: Some(BTreeMap::new()) })))
    }

    fn state(&self) -> MutexGuard<'_, HeldDisk> {
        self.0.lock().expect("the held disk")
    }

    /// Writes the held additions of the session in `folder`. A failure puts its journal back and releases its lock.
    fn commit(&self, folder: &Path) -> Result<(), Failure> {
        let mut state = self.state();
        let files = state.files.take().unwrap_or_default();
        let written = admission::research(folder).map_err(refused).and_then(|()| {
            let why = |e: io::Error| io::Error::new(e.kind(), format!("the research session was not written: {e}"));
            state.extend(&files).map_err(|e| failed(why(e)))
        });
        if written.is_err() {
            state.disk = None;
        }
        written
    }
}

fn failed(e: io::Error) -> Failure {
    (M6H_E_SESSION, c600_session::fresh::said(&e))
}

fn refused(e: c600_command::Error) -> Failure {
    (M6H_E_SESSION, format!("{}: {}", e.code, e.detail))
}

impl HeldDisk {
    fn real(&mut self) -> io::Result<&mut Box<dyn Disk>> {
        self.disk.as_mut().ok_or_else(|| io::ErrorKind::NotConnected.into())
    }

    fn extend(&mut self, files: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
        // Turns the journal from one content into another by its tail alone.
        fn change(disk: &mut dyn Disk, from: &[u8], to: &[u8]) -> io::Result<()> {
            let kept = from.iter().zip(to).take_while(|(a, b)| a == b).count();
            if kept < from.len() {
                disk.truncate(JOURNAL, kept as u64)?;
            }
            if kept < to.len() {
                disk.append(JOURNAL, &to[kept..])?;
            }
            disk.sync(JOURNAL)
        }
        let disk = self.real()?.as_mut();
        for (name, bytes) in files.iter().filter(|(name, _)| *name != JOURNAL) {
            disk.create(name, bytes)?;
            disk.sync(name)?;
        }
        let Some(new) = files.get(JOURNAL) else { return Ok(()) };
        let old = disk.read(JOURNAL)?.unwrap_or_default();
        change(disk, &old, new).map_err(|e| {
            let back = disk.read(JOURNAL).and_then(|now| match now.unwrap_or_default() {
                now if now == old => Ok(()),
                now => change(disk, &now, &old),
            });
            match back {
                Ok(()) => e,
                Err(undo) => io::Error::new(e.kind(), format!("{e}, and its journal could not be put back: {undo}")),
            }
        })
    }
}

impl Disk for Held {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut state = self.state();
        if let Some(bytes) = state.files.as_ref().and_then(|files| files.get(name)) {
            return Ok(Some(bytes.clone()));
        }
        state.real()?.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if self.state().files.is_none() {
            return self.state().real()?.append(name, bytes);
        }
        let mut whole = self.read(name)?.unwrap_or_default();
        whole.extend_from_slice(bytes);
        self.create(name, &whole)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut state = self.state();
        match &mut state.files {
            Some(files) => {
                files.insert(name.to_owned(), bytes.to_vec());
                Ok(())
            }
            None => state.real()?.create(name, bytes),
        }
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        if self.state().files.is_none() {
            return self.state().real()?.truncate(name, len);
        }
        let mut whole = self.read(name)?.ok_or(io::ErrorKind::NotFound)?;
        whole.truncate(len as usize);
        self.create(name, &whole)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        let mut state = self.state();
        if state.files.is_some() {
            return Ok(());
        }
        state.real()?.sync(name)
    }
    fn lock(&mut self) -> io::Result<()> {
        self.state().real()?.lock()
    }
}

const WAITING: u8 = 0;
const RUNNING: u8 = 1;
const CANCELLED: u8 = 2;
/// Its result is being published, or was: until the worker reports, that can still fail.
const PUBLISHING: u8 = 3;
/// It ended with nothing published.
const FAILED: u8 = 4;
/// It ended, and nobody can say whether it was published.
const UNCERTAIN: u8 = 5;

/// One winner between cancellation and publication, independent of frame polling.
#[derive(Clone)]
struct Ticket {
    id: u64,
    phase: Arc<AtomicU8>,
    stop: Cancel,
}
impl Ticket {
    fn new(id: u64) -> Self {
        Self { id, phase: Arc::new(AtomicU8::new(WAITING)), stop: Cancel::new() }
    }
    fn start(&self) -> bool {
        self.phase.compare_exchange(WAITING, RUNNING, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
    /// The end of the work, which is `ready` to publish or failed. False when a cancel came first.
    fn publish(&self, ready: bool) -> bool {
        let end = if ready { PUBLISHING } else { FAILED };
        self.phase.compare_exchange(RUNNING, end, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }
    /// The publication itself failed.
    fn fail(&self) {
        self.end(FAILED);
    }
    fn end(&self, phase: u8) {
        let _ = self.phase.compare_exchange(PUBLISHING, phase, Ordering::AcqRel, Ordering::Acquire);
    }
    fn cancel(&self) -> bool {
        let won = self
            .phase
            .try_update(Ordering::AcqRel, Ordering::Acquire, |phase| (phase <= RUNNING).then_some(CANCELLED))
            .is_ok();
        if won {
            self.stop.cancel();
        }
        won
    }
    fn phase(&self) -> u8 {
        self.phase.load(Ordering::Acquire)
    }
}

struct Job {
    ticket: Ticket,
    row: JobRow,
}
enum Work {
    Read(String, PathBuf),
    Write(String, Grant),
    Row(ProgramJob),
}
struct Opened {
    layer: Shared,
    shell: Shell,
    revision: Revision,
    digest: String,
    restored: Value,
    /// Folders beside a new session in which another creation has begun and not ended.
    unfinished: Vec<PathBuf>,
    /// The digest of its journal's first frame, for the record of a run alone.
    genesis: String,
}
enum Snapshot {
    Open(Result<Opened, Failure>),
    Grant { job: u64, name: String, digest: String, answer: Value, len: u64 },
    Row { job: u64, receipt: Receipt, revision: Revision, digest: String, answer: Option<Fp5>, value: Option<Value>, files: Vec<(String, u64)> },
}

fn grant_names(row: &str, args: &Value) -> Vec<String> {
    let mut names = Vec::new();
    match row {
        "research.archive.import" => {
            if let Some(m) = args.get("manifest").and_then(Value::as_str) { names.push(m.to_owned()); }
            if let Some(ms) = args.get("members").and_then(Value::as_array) {
                names.extend(ms.iter().filter_map(Value::as_str).map(str::to_owned));
            }
        }
        "research.check.run" => {
            if let Some(c) = args.get("certificate").and_then(Value::as_str) { names.push(c.to_owned()); }
            if let Some(ins) = args.get("inputs").and_then(Value::as_object) {
                names.extend(ins.values().filter_map(Value::as_str).map(str::to_owned));
            }
        }
        "research.claim.make" | "research.claim.edit" => {
            let text = if row == "research.claim.make" { "claim" } else { "edit" };
            let shots = args.get(text).and_then(|text| text.get("pictures")).and_then(Value::as_array);
            let shots = shots.into_iter().flatten().filter_map(|shot| shot.get("digest"));
            let digests = shots.chain(args.get("origin").and_then(|origin| origin.get("picture")));
            names.extend(digests.filter_map(Value::as_str).map(|digest| format!("picture/{digest}")));
        }
        _ => {}
    }
    names
}

/// Whether `answer` is that of a run which was run again and came out the same.
fn same_again(row: &str, answer: &Fp5) -> bool {
    let kind = || answer.get("answer")?.get("answer")?.get("kind")?.as_text();
    row == "research.run.reproduce" && kind() == Some("same")
}

fn evidence_summary<'a>(row: &str, answer: Option<&'a Fp5>) -> (&'a str, u64, u64) {
    let Some(inner) = answer.and_then(|a| a.get("answer")) else { return ("", 0, 0) };
    let verdict = |v: Option<&Fp5>| match v.and_then(|v| v.get("kind")).and_then(Fp5::as_text) {
        Some("pass") => 1,
        Some("fail") => 2,
        Some("not_applicable") => 3,
        _ => 0,
    };
    let repro = |v: Option<&Fp5>| match v.and_then(|v| v.get("kind")).and_then(Fp5::as_text) {
        Some("same") => 1,
        Some("not_run") => 2,
        Some("refused") => 3,
        _ => 0,
    };
    fn list(v: Option<&Fp5>) -> &[Fp5] {
        match v { Some(Fp5::List(items)) => items.as_slice(), _ => &[] }
    }
    let nat = |v: Option<&Fp5>| match v { Some(Fp5::Int(n)) => (*n).max(0) as u64, _ => 0 };
    match row {
        "research.archive.import" => (
            inner.get("manifest").and_then(|m| m.get("sha256")).and_then(Fp5::as_text).unwrap_or(""),
            nat(inner.get("totals").and_then(|t| t.get("missing"))),
            nat(inner.get("totals").and_then(|t| t.get("records"))),
        ),
        "research.claims" => {
            let rows = list(inner.get("rows"));
            let ready = rows.iter().filter(|r| {
                r.get("preflight").and_then(|p| p.get("kind")).and_then(Fp5::as_text) == Some("ready")
            }).count() as u64;
            ("", rows.len() as u64, ready)
        }
        "research.check.run" => {
            let checks = list(inner.get("checks"));
            (inner.get("run").and_then(Fp5::as_text).unwrap_or(""), verdict(checks.first().and_then(|c| c.get("verdict"))), checks.len() as u64)
        }
        "research.check.report" => (
            inner.get("run").and_then(Fp5::as_text).unwrap_or(""),
            verdict(inner.get("report").and_then(|r| r.get("verdict"))),
            nat(inner.get("check")),
        ),
        "research.run.reproduce" => (inner.get("run").and_then(Fp5::as_text).unwrap_or(""), repro(inner.get("answer")), 0),
        "research.bundle.export" | "research.obligation.export" => (inner.get("sha256").and_then(Fp5::as_text).unwrap_or(""), 0, 0),
        _ => ("", list(inner.get("rows")).len() as u64, 0),
    }
}

fn report_refused<T>(shell: &ShellHost, op: &str, res: Result<T, Failure>) -> Result<T, Failure> {
    if let Err((_, ref msg)) = res {
        let opening = shell.research.session.as_ref().map_or(0, |s| s.ev_opening);
        let code = msg.split_once(": ").map_or(msg.as_str(), |(c, _)| c);
        crate::evidence::research_refused(opening, op, code);
    }
    res
}

type Ready = (Opened, Host<'static>, Shell);

/// Opens the session, unless a cancel comes before it is published, or before the first write to an existing one. The
/// proof stands for the program's files, which every session needs.
fn open(
    _: &overlay::Gate,
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    reopen: bool,
    ticket: &Ticket,
) -> Result<Ready, Failure> {
    let cancelled = || (M6H_E_HOST, cmd_code::BY_USER.to_owned());
    if reopen {
        let result = stopped_by_user(ticket)
            .and_then(|()| SessionDisk::existing_with(folder, RESEARCH).map_err(refused))
            .and_then(|disk| load(assets, cache, folder, disk, ticket));
        if !ticket.publish(result.is_ok()) {
            return Err(result.err().unwrap_or_else(cancelled));
        }
        let (ready, held) = result?;
        held.commit(folder).inspect_err(|_| ticket.fail())?;
        return Ok(ready);
    }
    let (built, unfinished) = create(assets, cache, folder, ticket)?;
    // It exists now: what fails from here on leaves it where it is.
    let disk = built.open().map_err(|e| (M6H_E_SESSION, e.to_string()))?;
    load(assets, cache, folder, disk, ticket)
        .and_then(|(ready, held)| held.commit(folder).map(|()| ready))
        .map(|(opened, host, stop)| (Opened { unfinished, ..opened }, host, stop))
        .map_err(|(code, why)| (code, built.not_open(why).to_string()))
}

/// Makes a new session in `folder` and publishes it, unless a cancel comes before. Answers with the unfinished folders
/// beside it too.
fn create(
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    ticket: &Ticket,
) -> Result<(Built, Vec<PathBuf>), Failure> {
    let ended = |failure: Failure| {
        ticket.publish(false);
        failure
    };
    stopped_by_user(ticket).map_err(ended)?;
    let fresh = Fresh::start(folder, RESEARCH).map_err(|e| ended(failed(e)))?;
    let unfinished = fresh.beside().to_vec();
    if let Err((code, why)) = begin(assets, cache, &fresh, ticket) {
        return Err(ended((code, fresh.fail(why))));
    }
    // The one decision between a cancel and the publication, right before the rename.
    let decide = || if ticket.publish(true) { Ok(()) } else { Err(io::Error::other(cmd_code::BY_USER)) };
    fresh.publish(decide).map(|built| (built, unfinished)).map_err(|e| {
        match e {
            NotOpen::Refused(_) => {
                ticket.publish(false);
                ticket.fail();
            }
            NotOpen::Uncertain(_) => ticket.end(UNCERTAIN),
            NotOpen::Published(_) => {}
        }
        (M6H_E_SESSION, e.to_string())
    })
}

fn stopped_by_user(ticket: &Ticket) -> Result<(), Failure> {
    if ticket.stop.is_cancelled() {
        return Err((M6H_E_HOST, cmd_code::BY_USER.to_owned()));
    }
    Ok(())
}

fn loaded(assets: &Path, cache: &OnceLock<Loaded>) -> Result<Loaded, Failure> {
    if let Some(loaded) = cache.get() {
        return Ok(loaded.clone());
    }
    let loaded = Loaded::load(assets).map_err(|r| (M6H_E_HOST, format!("{}: {}", r.code, r.message)))?;
    let _ = cache.set(loaded.clone());
    Ok(loaded)
}

fn whole(layer: &Layer) -> Result<(), Failure> {
    layer.recovery().map_or(Ok(()), |e| Err((M6H_E_SESSION, format!("research recovery: {e:?}"))))
}

/// Everything of a new session: its marker, the two indexes of no import and the start of its journal.
fn begin(assets: &Path, cache: &OnceLock<Loaded>, fresh: &Fresh, ticket: &Ticket) -> Result<(), Failure> {
    let id = new_identity()?;
    let mut made = fresh.folder(RESEARCH_SUBDIR).and_then(|()| fresh.file(MARKER, id.as_bytes()));
    for (name, bytes) in files::first_indexes() {
        made = made.and_then(|()| fresh.file(&format!("{RESEARCH_SUBDIR}/{name}"), &bytes));
    }
    made.map_err(failed)?;
    stopped_by_user(ticket)?;
    let kernel = loaded(assets, cache)?.kernel().clone();
    stopped_by_user(ticket)?;
    let store = JournalStore::fresh(fresh).map_err(|e| (M6H_E_SESSION, format!("research journal: {e:?}")))?;
    let solved = kernel.solved();
    let none = kernel.protected_set(&[]).map_err(|e| (M6H_E_SESSION, format!("{e:?}")))?;
    let (table, secret) = (panel::table(), Secret::launch());
    whole(&CommandLayer::new_with_profile(kernel, table, secret, store, &id, solved, none, Profile::Research))
}

/// Prepares the session that `disk` holds: nothing is written before the caller commits the disk it gets back.
fn load(
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    disk: SessionDisk,
    ticket: &Ticket,
) -> Result<(Ready, Held), Failure> {
    let mut held = Held::new(Box::new(disk));
    let id = checked_session(&mut held, Profile::Research)?;
    if held.read(MARKER).map_err(failed)?.as_deref() != Some(id.as_bytes()) {
        return Err((M6H_E_SESSION, "research session identity missing or inconsistent".into()));
    }
    let loaded = loaded(assets, cache)?;
    stopped_by_user(ticket)?;
    let store =
        JournalStore::open(Box::new(held.clone())).map_err(|e| (M6H_E_SESSION, format!("research journal: {e:?}")))?;
    let secret = Secret::launch();
    let mut layer = CommandLayer::open(loaded.kernel().clone(), panel::table(), secret.clone(), store)
        .map_err(|e| (M6H_E_SESSION, format!("research reopen: {e:?}")))?;
    whole(&layer)?;
    stopped_by_user(ticket)?;
    c600_tools::workspace::install(&mut layer);
    let mut host = Host::owned(loaded, Grant::new());
    host.serve(&mut layer).map_err(|e| (M6H_E_HOST, format!("{}: {}", e.code, e.detail)))?;
    host.set_stopper(ticket.stop.clone());
    host.restore(&layer, &folder.join(RESEARCH_SUBDIR));
    stopped_by_user(ticket)?;
    let opened = Opened {
        revision: layer.revision().clone(),
        digest: host.research(),
        restored: fp5_to_value(host.restored()),
        unfinished: Vec::new(),
        genesis: crate::evidence::start_of(folder),
        layer: Arc::new(Mutex::new(layer)),
        shell: Shell::new(secret.clone(), &id),
    };
    Ok(((opened, host, Shell::new(secret, &format!("{id}-stop"))), held))
}

/// Whether a file with so many names, these Windows attributes and this reparse tag is one file under one name. A file that a
/// synchronising program keeps is.
#[cfg_attr(not(windows), allow(dead_code))]
fn one_file(names: u32, attributes: u32, tag: u32) -> bool {
    names == 1 && !c600_platform::legacy::is_link(attributes, tag)
}

// Windows stable Rust does not expose link count on Metadata. Keep the native
// handle inspection here at the C boundary until the platform supplies it.
#[cfg(windows)]
mod native {
    use std::{
        ffi::c_void,
        fs::{File, OpenOptions},
        io,
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        path::Path,
    };
    pub fn check(file: &File) -> io::Result<()> {
        #[repr(C)]
        struct Information {
            attributes: u32,
            times: [u32; 6],
            volume: u32,
            size: [u32; 2],
            links: u32,
            index: [u32; 2],
        }
        /// `FileAttributeTagInfo`: the attributes and the reparse tag, two DWORDs.
        const ATTRIBUTE_TAG: i32 = 9;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetFileInformationByHandle(handle: *mut c_void, info: *mut Information) -> i32;
            fn GetFileInformationByHandleEx(handle: *mut c_void, class: i32, info: *mut c_void, size: u32) -> i32;
        }
        let mut info = std::mem::MaybeUninit::<Information>::uninit();
        // SAFETY: the borrowed file owns a live handle and the output has the
        // documented BY_HANDLE_FILE_INFORMATION layout (thirteen DWORDs).
        let info = unsafe {
            if GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) == 0 {
                return Err(io::Error::last_os_error());
            }
            info.assume_init()
        };
        let mut told = [0u32; 2];
        // Only a reparse point has a tag, and not every file system answers for another file.
        if info.attributes & 0x400 != 0 {
            let size = std::mem::size_of_val(&told) as u32;
            // SAFETY: the same live handle, and the output has the documented FILE_ATTRIBUTE_TAG_INFO layout and this size.
            let done = unsafe {
                GetFileInformationByHandleEx(file.as_raw_handle(), ATTRIBUTE_TAG, told.as_mut_ptr().cast(), size)
            };
            if done == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if !super::one_file(info.links, info.attributes, told[1]) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
    pub fn guard(path: &Path) -> io::Result<Option<File>> {
        // BACKUP_SEMANTICS opens a directory. Deny delete sharing to pin its name.
        OpenOptions::new().access_mode(0x80).share_mode(3).custom_flags(0x02000000).open(path).map(Some)
    }
}
#[cfg(not(windows))]
mod native {
    use std::{fs::File, io, path::Path};
    pub fn check(file: &File) -> io::Result<()> {
        c600_session::fresh::one_name(file)
    }
    pub fn guard(_: &Path) -> io::Result<Option<File>> {
        Ok(None)
    }
}

fn process(host: &mut Host<'static>, layer: &Shared, control: &mut Shell, ticket: Ticket, work: Work) -> Snapshot {
    let job = ticket.id;
    let started = ticket.start();
    host.set_stopper(ticket.stop.clone());
    let reading = matches!(work, Work::Read(..));
    let (name, grant) = match work {
        Work::Row(program) => {
            let local = program.job;
            let command = program.command.clone();
            let tracked = crate::evidence::active().then(|| grant_names(&program.row, &program.args)).unwrap_or_default();
            let computed = started.then(|| host.compute(program)).and_then(Result::ok);
            let mut layer = layer.lock().expect("research layer");
            let live = layer.live_jobs().into_iter().find(|j| j.id == local).expect("an admitted research job");
            let receipt = computed.and_then(|done| host.finish_if(&mut layer, done, |ready| ticket.publish(ready)));
            let receipt = receipt.unwrap_or_else(|| {
                if ticket.phase() == CANCELLED {
                    let _ = control.invoke(&mut layer, JOB_STOP_ROW, json::object([("job", Value::Int(local as i64))]));
                } else {
                    ticket.publish(false);
                    let _ = layer.finish_program_job_with(
                        local,
                        Err(c600_command::Error::new(GRANT_MISMATCH, "invalid research invocation")),
                    );
                }
                layer.outcome(&command, &live.request).expect("settled job")
            });
            if !matches!(receipt.status, Status::Completed(_)) {
                ticket.fail();
            }
            let revision = layer.revision().clone();
            let answer = host.read(&layer, &receipt).answer;
            drop(layer);
            let files = if crate::evidence::active() && matches!(receipt.status, Status::Completed(_)) {
                let mut out = Vec::with_capacity(tracked.len());
                for (i, n) in tracked.iter().enumerate() {
                    if let Some(sha) = host.grant().digest(n) {
                        out.push((sha.to_owned(), host.grant().bytes(n).map_or(0, |b| b.len() as u64)));
                    } else if i == 0 {
                        if let Some(sha) = answer.as_ref().and_then(|a| a.get("answer"))
                            .and_then(|a| a.get("checks")).and_then(|c| match c { Fp5::List(v) => v.first(), _ => None })
                            .and_then(|c| c.get("certificate")).and_then(Fp5::as_text) {
                            out.push((sha.to_owned(), 0));
                        }
                    }
                }
                out
            } else {
                Vec::new()
            };
            let value = answer.as_ref().map(fp5_to_value);
            return Snapshot::Row { job, receipt, revision, digest: host.research(), answer, value, files };
        }
        Work::Read(name, path) => {
            let result = if started {
                Grant::new().read_checked(&name, &path, &ticket.stop, native::check)
            } else {
                Err(std::io::ErrorKind::Interrupted.into())
            };
            (name, result)
        }
        Work::Write(name, grant) => (name, Ok(grant)),
    };
    let mut detail = Value::Null;
    let (state, code) = if !ticket.publish(grant.is_ok()) {
        ("cancelled", Some(cmd_code::BY_USER))
    } else {
        match grant {
            Ok(grant) => {
                host.grant_mut().add(grant);
                ("ready", None)
            }
            Err(e) => {
                detail = Value::String(e.to_string());
                ("error", Some(cmd_code::NOT_GRANTED))
            }
        }
    };
    // The file the name stands for now: after a failed or cancelled replacement, still the earlier one.
    let hash = host.grant().digest(&name).filter(|_| reading).map(str::to_owned);
    let lists = host.grant().lists(&name).filter(|_| reading && state == "ready");
    let digest = host.research();
    let mut answer = json::object([
        ("job", Value::Int(job as i64)),
        ("name", Value::String(name.clone())),
        ("state", Value::String(state.into())),
        ("sha256", hash.map_or(Value::Null, Value::String)),
        ("code", code.map_or(Value::Null, |s| Value::String(s.into()))),
        ("detail", detail),
        ("research", Value::String(digest.clone())),
    ]);
    if let (Value::Object(fields), Some(lists)) = (&mut answer, lists) {
        fields.insert("lists".into(), Value::Array(lists.into_iter().map(Value::String).collect()));
    }
    let len = if crate::evidence::active() && reading && state == "ready" {
        host.grant().bytes(&name).map_or(0, |b| b.len() as u64)
    } else {
        0
    };
    Snapshot::Grant { job, name, digest, answer, len }
}
struct Session {
    base: u64,
    next: u64,
    to: Option<Sender<(Ticket, Work)>>,
    from: Receiver<Snapshot>,
    thread: Option<JoinHandle<()>>,
    opening: Ticket,
    failure: Option<Failure>,
    opened: Option<Opened>,
    live: BTreeMap<u64, Job>,
    /// The jobs that ended by publishing their result.
    published: BTreeSet<u64>,
    grants: BTreeMap<String, Value>,
    receipts: BTreeMap<(String, String), Receipt>,
    answers: BTreeMap<u64, Fp5>,
    results: VecDeque<ResultRow>,
    last_valid: BTreeMap<String, u64>,
    /// Whether a run of the session came out the same again since it was opened.
    reproduced: bool,
    research_digest: String,
    ev_opening: u64,
    ev_jobs: BTreeMap<u64, u64>,
    ev_by_cmd: BTreeMap<(String, String), (u64, String)>,
    ev_loading_read: BTreeSet<u64>,
}
impl Drop for Session {
    fn drop(&mut self) {
        for job in self.live.values() {
            job.ticket.cancel();
        }
        drop(self.to.take());
        let died = self.thread.take().is_some_and(|thread| thread.join().is_err());
        let _ = self.pump();
        self.leave(if died { crate::evidence::Fate::Unknown } else { crate::evidence::Fate::Cancelled });
        if self.ev_opening != 0 {
            crate::evidence::research_close(self.ev_opening);
        }
    }
}

fn stopped() -> Refusal {
    Refusal::new(WORKER_STOPPED, "the research worker stopped")
}
fn unavailable() -> Failure {
    (M6H_E_SESSION, "no research session is ready".into())
}

impl Session {
    /// Tells of all work that has no end yet that it ended by `fate`.
    fn leave(&mut self, fate: crate::evidence::Fate) {
        for ev_id in std::mem::take(&mut self.ev_jobs).into_values() {
            crate::evidence::research_end(self.ev_opening, ev_id, fate, &self.research_digest, "", 0, 0);
        }
    }

    /// Starts to open a session. Its worker first waits for the end of `previous`, an opening that came to nothing.
    fn start(
        gate: overlay::Gate,
        assets: PathBuf,
        cache: Arc<OnceLock<Loaded>>,
        folder: PathBuf,
        reopen: bool,
        previous: Option<Session>,
        watch: Watch,
    ) -> Result<Session, Failure> {
        let base = NEXT_OPEN.fetch_add(1, Ordering::Relaxed) << 32;
        let opening = Ticket::new(base);
        let ticket = opening.clone();
        let (send, inbox) = channel();
        let (out, from) = channel();
        let thread = std::thread::Builder::new()
            .name("c600-shell-research".into())
            .spawn(move || {
                drop(previous);
                let watched = || {
                    let watch = watch.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    watch.iter().for_each(|watch| watch());
                };
                watched();
                if !ticket.start() {
                    return;
                }
                let (opened, mut host, mut control) = match open(&gate, &assets, &cache, &folder, reopen, &ticket) {
                    Ok(loaded) => loaded,
                    Err(e) => {
                        let _ = out.send(Snapshot::Open(Err(e)));
                        return;
                    }
                };
                let layer = opened.layer.clone();
                if out.send(Snapshot::Open(Ok(opened))).is_err() {
                    return;
                }
                while let Ok((ticket, work)) = inbox.recv() {
                    watched();
                    if out.send(process(&mut host, &layer, &mut control, ticket, work)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| (M6H_E_HOST, e.to_string()))?;
        let row = JobRow {
            owner: M6H_JOB_RESEARCH,
            job: base,
            command: format!("open/{base}"),
            request: String::new(),
            row: None,
            running: true,
            progress: None,
        };
        let live = BTreeMap::from([(base, Job { ticket: opening.clone(), row })]);
        let ev_opening = crate::evidence::research_open(reopen);
        let mut ev_jobs = BTreeMap::new();
        if ev_opening != 0 {
            ev_jobs.insert(base, crate::evidence::research_begin(ev_opening, "research.open", None));
        }
        Ok(Session {
            base,
            next: base + 1,
            to: Some(send),
            from,
            thread: Some(thread),
            opening,
            failure: None,
            opened: None,
            live,
            published: BTreeSet::new(),
            grants: BTreeMap::new(),
            receipts: BTreeMap::new(),
            answers: BTreeMap::new(),
            results: VecDeque::new(),
            last_valid: BTreeMap::new(),
            reproduced: false,
            research_digest: String::new(),
            ev_opening,
            ev_jobs,
            ev_by_cmd: BTreeMap::new(),
            ev_loading_read: BTreeSet::new(),
        })
    }

    fn enqueue(&mut self, work: Work, command: String, request: String, row: Option<String>) -> Result<u64, Failure> {
        let job = self.next;
        self.next += 1;
        let ticket = Ticket::new(job);
        let ev_op = (self.ev_opening != 0).then(|| {
            row.clone().unwrap_or_else(|| match &work {
                Work::Read(..) => "research.grant.read".to_owned(),
                Work::Write(..) => "research.grant.write".to_owned(),
                Work::Row(_) => "research.row".to_owned(),
            })
        });
        self.to
            .as_ref()
            .ok_or_else(unavailable)?
            .send((ticket.clone(), work))
            .map_err(|_| (M6H_E_HOST, stopped().message))?;
        if let Some(op) = ev_op {
            let cmd_ref = (!request.is_empty()).then_some(command.as_str());
            let ev_id = crate::evidence::research_begin(self.ev_opening, &op, cmd_ref);
            self.ev_jobs.insert(job, ev_id);
            if !request.is_empty() {
                self.ev_by_cmd.insert((command.clone(), request.clone()), (ev_id, op));
            }
        }
        self.live.insert(
            job,
            Job {
                ticket,
                row: JobRow { owner: M6H_JOB_RESEARCH, job, command, request, row, running: false, progress: None },
            },
        );
        Ok(job)
    }

    fn grant(&mut self, name: &str, work: Work) -> Result<Value, Failure> {
        let job = self.enqueue(work, format!("grant/{}", self.next), String::new(), None)?;
        self.refresh();
        let answer = json::object([
            ("version", Value::Int(RESULTS_VERSION)),
            ("job", Value::Int(job as i64)),
            ("name", Value::String(name.to_owned())),
            ("state", Value::String("loading".into())),
            ("research", Value::String(self.research_digest.clone())),
        ]);
        self.grants.insert(name.to_owned(), answer.clone());
        Ok(answer)
    }

    /// Pending grant generations invalidate old snapshots immediately. FIFO delivery
    /// ensures a row always sees exactly the grants accepted before its invocation.
    fn refresh(&mut self) {
        if let Some(open) = &self.opened {
            self.research_digest = open.digest.clone();
            for job in self.live.values().filter(|j| j.row.row.is_none() && j.ticket.phase() != CANCELLED) {
                self.research_digest =
                    c600_digest::sha256_hex(format!("{}/{}", self.research_digest, job.ticket.id).as_bytes());
            }
        }
    }

    fn pump(&mut self) -> Result<(), Refusal> {
        loop {
            match self.from.try_recv() {
                Ok(Snapshot::Open(result)) => {
                    self.live.remove(&self.base);
                    let ev_id = self.ev_jobs.remove(&self.base).unwrap_or(0);
                    match result {
                        Ok(opened) => {
                            crate::evidence::research_end(
                                self.ev_opening, ev_id, crate::evidence::Fate::Completed, &opened.digest, &opened.genesis, 0, 0,
                            );
                            self.published.insert(self.base);
                            self.opened = Some(opened);
                        }
                        Err(error) => {
                            let phase = self.opening.phase();
                            if phase == UNCERTAIN {
                                crate::evidence::lose();
                            }
                            let fate = if phase == CANCELLED {
                                crate::evidence::Fate::Cancelled
                            } else {
                                crate::evidence::Fate::Failed
                            };
                            crate::evidence::research_end(self.ev_opening, ev_id, fate, "", "", 0, 0);
                            // A session that was published stands, although it is not open.
                            if phase == PUBLISHING {
                                self.published.insert(self.base);
                            }
                            self.failure = Some(error);
                        }
                    }
                }
                Ok(Snapshot::Grant { job, name, digest, answer, len }) => {
                    self.live.remove(&job);
                    if let Some(ev_id) = self.ev_jobs.remove(&job) {
                        let (fate, sha) = match answer.get("state").and_then(Value::as_str) {
                            Some("ready") => (
                                crate::evidence::Fate::Completed,
                                answer.get("sha256").and_then(Value::as_str).unwrap_or(""),
                            ),
                            Some("cancelled") => (crate::evidence::Fate::Cancelled, ""),
                            _ => (crate::evidence::Fate::Refused, ""),
                        };
                        crate::evidence::research_end(self.ev_opening, ev_id, fate, &digest, sha, len, 0);
                    }
                    if answer.get("state").and_then(Value::as_str) == Some("ready") {
                        self.published.insert(job);
                    }
                    self.opened.as_mut().unwrap().digest = digest;
                    if self.grants.get(&name).and_then(|v| v.get("job")).and_then(Value::as_i64) == Some(job as i64) {
                        self.grants.insert(name, answer);
                    }
                }
                Ok(Snapshot::Row { job, mut receipt, revision, digest, answer, value, files }) => {
                    let open = self.opened.as_mut().unwrap();
                    open.revision = revision;
                    open.digest = digest.clone();
                    let row = self.live.remove(&job).unwrap().row;
                    if matches!(receipt.status, Status::UnknownOutcome) {
                        crate::evidence::lose();
                    }
                    if let Some(ev_id) = self.ev_jobs.remove(&job) {
                        let row_name = row.row.as_deref().unwrap_or("");
                        let completed = matches!(receipt.status, Status::Completed(_));
                        if completed {
                            for (i, (sha, len)) in files.iter().enumerate() {
                                crate::evidence::research_file(self.ev_opening, ev_id, i as u64, sha, *len);
                            }
                        }
                        let fate = match &receipt.status {
                            Status::Completed(_) => crate::evidence::Fate::Completed,
                            Status::Refused(_) => crate::evidence::Fate::Refused,
                            Status::Failed(_) => crate::evidence::Fate::Failed,
                            Status::Cancelled(CancelReason::Superseded(_)) => crate::evidence::Fate::Superseded,
                            Status::Cancelled(_) => crate::evidence::Fate::Cancelled,
                            _ => crate::evidence::Fate::Unknown,
                        };
                        let (primary, order, actions) = if completed {
                            let (p, o, a) = evidence_summary(row_name, answer.as_ref());
                            (p, o, if row_name == "research.archive.import" { files.len() as u64 } else { a })
                        } else {
                            ("", 0, 0)
                        };
                        crate::evidence::research_end(self.ev_opening, ev_id, fate, &digest, primary, order, actions);
                    }
                    receipt.job = Some(job);
                    if matches!(receipt.status, Status::Completed(_)) {
                        self.published.insert(job);
                    }
                    if let (Status::Completed(completion), Some(answer)) = (&mut receipt.status, answer) {
                        if let Some(result) = &mut completion.result {
                            result.job = Some(job);
                            let name = row.row.expect("research row");
                            let state = answer.get("research").and_then(Fp5::as_text).unwrap().to_owned();
                            self.last_valid.insert(name.clone(), job);
                            self.reproduced |= same_again(&name, &answer);
                            self.answers.insert(job, answer);
                            self.results.push_back(ResultRow {
                                opening: String::new(),
                                owner: M6H_JOB_RESEARCH,
                                job,
                                command: receipt.command.clone(),
                                request: receipt.request.clone(),
                                row: Some(name),
                                kind: "program_value",
                                digest: result.digest.clone(),
                                state,
                                revision: Some(completion.revision.clone()),
                                made: Some(completion.revision.clone()),
                                reads: None,
                                effect: None,
                                value,
                            });
                            self.evict();
                        }
                    }
                    self.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected)
                    if self.to.is_none() || self.failure.is_some() || self.opening.phase() == CANCELLED =>
                {
                    break
                }
                Err(TryRecvError::Disconnected) => {
                    // It died, and nobody knows what its work came to.
                    self.leave(crate::evidence::Fate::Unknown);
                    return Err(stopped());
                }
            }
            self.refresh();
        }
        Ok(())
    }

    fn evict(&mut self) {
        let pinned = &self.last_valid;
        let old = |row: &ResultRow| !pinned.values().any(|id| *id == row.job);
        while self.answers.len() > VALUES.min(ANSWERS) {
            let row = self.results.iter_mut().find(|r| old(r) && r.value.is_some()).unwrap();
            row.value = None;
            self.answers.remove(&row.job);
        }
        while self.results.len() > RESULTS {
            self.results.remove(self.results.iter().position(old).unwrap());
        }
    }

    /// The jobs that still hold something. A cancelled row job is one of them until its worker frees the lane; a
    /// cancelled opening or grant holds nothing.
    fn live_jobs(&self) -> Vec<JobRow> {
        self.live
            .values()
            .filter(|j| j.ticket.phase() != CANCELLED || j.row.row.is_some())
            .map(|j| {
                let mut row = j.row.clone();
                row.running = j.ticket.phase() != WAITING;
                row
            })
            .collect()
    }

    fn cancel(&mut self, id: u64) -> Result<(), Refusal> {
        let ticket = self.live.get(&id).map(|job| &job.ticket);
        if ticket.is_some_and(Ticket::cancel) {
            // The ticket makes publication impossible now. Only the worker settles
            // the receipt, after job.stop releases the command lane for a retry.
            self.refresh();
            Ok(())
        } else if self.published.contains(&id) {
            Err(Refusal::new(TOO_LATE, "the research job has published its result"))
        } else if ticket.is_some_and(|ticket| ticket.phase() == PUBLISHING) {
            Err(Refusal::new(JOB_PUBLISHING, "the research job is being published; its outcome follows"))
        } else if id == self.base && self.opening.phase() == UNCERTAIN {
            let why = "it is not certain that the research session was made; its status says where to look";
            Err(Refusal::new(JOB_UNCERTAIN, why))
        } else {
            Err(Refusal::new(JOB_NOT_LIVE, format!("the research job {id} is not live")))
        }
    }

    /// Whether this opening came to nothing: it failed, or it was cancelled in time.
    fn ended(&mut self) -> bool {
        let stopped = self.pump().is_err();
        self.opened.is_none() && (stopped || self.failure.is_some() || self.opening.phase() == CANCELLED)
    }
    /// The state, the code and the message of the opening, for the research status.
    fn told(&self) -> (&'static str, Value, Value) {
        let text = |text: &str| Value::String(text.into());
        let Some((_, why)) = &self.failure else {
            return match self.opening.phase() {
                CANCELLED => ("cancelled", text(cmd_code::BY_USER), Value::Null),
                _ if self.opened.is_some() => ("open", Value::Null, Value::Null),
                _ => ("loading", Value::Null, Value::Null),
            };
        };
        match self.opening.phase() {
            // Only what could not be taken back is worth a word.
            CANCELLED if why == cmd_code::BY_USER => ("cancelled", text(cmd_code::BY_USER), Value::Null),
            CANCELLED => ("cancelled", text(cmd_code::BY_USER), text(why)),
            UNCERTAIN => ("uncertain", text(OPEN_UNCERTAIN), text(why)),
            _ if why.starts_with(GRANT_MISMATCH) => ("error", text(GRANT_MISMATCH), text(why)),
            _ => ("error", text("m6h:research.open_failed"), text(why)),
        }
    }
    fn read(&self, receipt: &Receipt) -> Read {
        let status = receipt.status.name();
        let (state, answer) = match &receipt.status {
            Status::Accepted | Status::Running(_) => (D2::Loading { job: receipt.job }, None),
            Status::Completed(completion) => match receipt.job.and_then(|id| self.answers.get(&id)) {
                None => (D2::Error { code: cmd_code::RESULT_GONE }, None),
                Some(value) => {
                    let research_moved = value.get("research").and_then(Fp5::as_text) != Some(&self.research_digest);
                    let state = if research_moved || completion.revision != self.opened.as_ref().unwrap().revision {
                        D2::Stale { at: Some(completion.revision.clone()), research_moved }
                    } else if panel::empty(value.get("answer")) {
                        D2::Empty
                    } else {
                        D2::Current
                    };
                    (state, Some(value.clone()))
                }
            },
            Status::Refused(error) | Status::Failed(error) if error.code.contains(":busy.") => {
                (D2::Busy { code: error.code }, None)
            }
            Status::Refused(error) | Status::Failed(error) => (D2::Error { code: error.code }, None),
            Status::Cancelled(CancelReason::ByUser) => (D2::Error { code: cmd_code::BY_USER }, None),
            Status::Cancelled(CancelReason::Budget) => (D2::Error { code: cmd_code::BUDGET_CEILING }, None),
            Status::Cancelled(_) => (D2::Stale { at: None, research_moved: false }, None),
            _ => (D2::Error { code: cmd_code::RESULT_GONE }, None),
        };
        Read { status, state, answer }
    }
}

/// What a test does on the worker's thread ([`crate::ShellHost::watch_research`]).
type Watch = Arc<Mutex<Option<WorkerWatch>>>;

#[derive(Default)]
pub struct Research {
    session: Option<Session>,
    cache: Arc<OnceLock<Loaded>>,
    watch: Watch,
}

impl Research {
    pub(crate) fn watch(&mut self, watch: Option<WorkerWatch>) {
        *self.watch.lock().unwrap_or_else(PoisonError::into_inner) = watch;
    }

    fn session_mut(&mut self) -> Result<&mut Session, Failure> {
        let session = self.session.as_mut().ok_or_else(unavailable)?;
        session.pump().map_err(|e| (M6H_E_HOST, e.message))?;
        if session.opened.is_none() {
            return Err(unavailable());
        }
        Ok(session)
    }
}

/// Whether a run of the open research session came out the same again since it was opened, for the level of the research
/// (LJ6); `None` without a session. The session holds only its own runs: what an archive brought is none of them.
pub(crate) fn reproduced(state: &mut Research) -> Option<bool> {
    Some(state.session_mut().ok()?.reproduced)
}

pub fn revision(state: &Research) -> Option<&Revision> {
    Some(&state.session.as_ref()?.opened.as_ref()?.revision)
}

// ----- host integration hooks (called by lib.rs and results.rs)

/// Takes what the research worker finished. Runs on the frame thread and never waits.
pub fn pump(state: &mut Research) -> Result<(), Refusal> {
    match state.session.as_mut() {
        Some(session) => session.pump(),
        None => Ok(()),
    }
}

/// The live research jobs, each with the owner `M6H_JOB_RESEARCH`.
pub fn jobs(state: &Research) -> Result<Vec<JobRow>, Refusal> {
    match state.session.as_ref() {
        Some(session) => Ok(session.live_jobs()),
        None => Ok(Vec::new()),
    }
}

/// The finished research jobs' results, oldest first. Each result's `state` is the research-data digest it was made
/// against (see `m6h_research_read` for full revision + research-digest staleness).
pub fn results(state: &Research) -> Result<Vec<ResultRow>, Refusal> {
    match state.session.as_ref() {
        Some(session) => Ok(session.results.iter().cloned().collect()),
        None => Ok(Vec::new()),
    }
}

/// The research-data digest that the open session's results are judged against; none without an open session.
pub fn current(state: &Research) -> Option<String> {
    state.session.as_ref().map(|session| session.research_digest.clone())
}

/// Cancels the live research job `job`; earlier valid results stay.
pub fn cancel(state: &mut Research, job: u64) -> Result<(), Refusal> {
    let Some(session) = state.session.as_mut() else {
        return Err(Refusal::new(JOB_NOT_LIVE, format!("the research job {job} is not live")));
    };
    session.cancel(job)
}

// ----- JSON helpers

fn fp5_to_value(value: &Fp5) -> Value {
    match value {
        Fp5::Null => Value::Null,
        Fp5::Bool(b) => Value::Bool(*b),
        Fp5::Int(n) => Value::Int(*n),
        Fp5::Text(s) => Value::String(s.clone()),
        Fp5::List(items) => Value::Array(items.iter().map(fp5_to_value).collect()),
        Fp5::Object(fields) => Value::Object(fields.iter().map(|(k, v)| (k.clone(), fp5_to_value(v))).collect()),
    }
}

fn value_to_fp5(value: &Value) -> Result<Fp5, Failure> {
    match value {
        Value::Null => Ok(Fp5::Null),
        Value::Bool(b) => Ok(Fp5::Bool(*b)),
        Value::Int(n) => Ok(Fp5::Int(*n)),
        Value::Number(raw) => {
            Err((M6H_E_INVALID_ARGUMENT, format!("the research arguments contain a non-integer number `{raw}`")))
        }
        Value::String(s) => Ok(Fp5::Text(s.clone())),
        Value::Array(items) => items.iter().map(value_to_fp5).collect::<Result<Vec<_>, _>>().map(Fp5::List),
        Value::Object(fields) => {
            let mut out = BTreeMap::new();
            for (k, v) in fields {
                out.insert(k.clone(), value_to_fp5(v)?);
            }
            Ok(Fp5::Object(out))
        }
    }
}

fn read_json(read: &Read, receipt: &Receipt, session: &Session) -> Value {
    let detail = match &receipt.status {
        Status::Refused(error) | Status::Failed(error) => Value::String(error.detail.clone()),
        _ => Value::Null,
    };
    let (state_name, job, code, at, research_moved) = match &read.state {
        D2::Current => ("current", None, None, None, false),
        D2::Empty => ("empty", None, None, None, false),
        D2::Loading { job } => ("loading", *job, None, None, false),
        D2::Busy { code } => ("busy", None, Some(*code), None, false),
        D2::Stale { at, research_moved } => ("stale", None, None, at.as_ref(), *research_moved),
        D2::Error { code } => ("error", None, Some(*code), None, false),
    };
    json::object([
        ("version", Value::Int(RESULTS_VERSION)),
        ("status", Value::String(read.status.to_owned())),
        ("state", Value::String(state_name.to_owned())),
        ("job", job.map_or(Value::Null, |id| Value::Int(id as i64))),
        ("code", code.map_or(Value::Null, |c| Value::String(c.to_owned()))),
        ("detail", detail),
        ("at", at.map_or(Value::Null, Revision::to_json)),
        ("research_moved", Value::Bool(research_moved)),
        ("current_revision", session.opened.as_ref().unwrap().revision.to_json()),
        ("current_research", Value::String(session.research_digest.clone())),
        ("answer", read.answer.as_ref().map_or(Value::Null, fp5_to_value)),
    ])
}

/// Checks that `row` is one of the built research rows; otherwise explains plainly why it is refused.
fn classify_row(layer: &Layer, row: &str) -> Result<(), Failure> {
    if ROWS.iter().any(|built| built.id == row) {
        return Ok(());
    }
    if row == "session.branch.select"
        || row.starts_with("research.")
        || row.starts_with("evidence.")
        || layer.table().row(row).is_none()
    {
        return Err((
            M6H_E_HOST,
            format!("{}: row `{row}` is not built in the research session", cmd_code::ROW_NOT_BUILT),
        ));
    }
    Err((
        M6H_E_HOST,
        format!(
            "{GRANT_MISMATCH}: row `{row}` belongs to the solving session and is not served in the research session"
        ),
    ))
}

// ----- the C interface

/// Opens a separate research session (`Profile::Research`) in `folder` (UTF-8, `folder_len` bytes). With `reopen` 0,
/// creates a new journal in a new or empty folder; with `reopen` 1, reopens an existing research session in `folder`,
/// restoring validated imports and listing recorded runs (marking missing, changed or invalid-provenance evidence as
/// `not_available`). A solving session's folder, and any folder inside another session's, is refused with
/// `LG3:capability.grant_mismatch`.
///
/// Returns {version, state: loading, job}. Poll status for completion, revision, digest and restored evidence. An
/// opening that fails or is cancelled leaves the folder as it was, unless its message says otherwise, and the next one
/// needs no [`m6h_research_close`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `folder` points to `folder_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_open(
    handle: *mut ShellHost,
    folder: *const u8,
    folder_len: usize,
    reopen: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let res = (|| {
                let folder = Path::new(utf8(folder, folder_len, "research folder")?);
                let reopen = match reopen {
                    0 => false,
                    1 => true,
                    other => {
                        return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a reopen flag of this interface")))
                    }
                };
                if shell.research.session.as_mut().is_some_and(|session| !session.ended()) {
                    return Err((M6H_E_SESSION, "a research session is already open or loading".into()));
                }
                let folder = std::path::absolute(folder).map_err(|e| (M6H_E_INVALID_ARGUMENT, e.to_string()))?;
                // Every session needs the program's files to be the ones that were built.
                let gate = shell.gate()?;
                let previous = shell.research.session.take();
                let (assets, cache) = (shell.assets.clone(), shell.research.cache.clone());
                let watch = shell.research.watch.clone();
                let session = Session::start(gate, assets, cache, folder, reopen, previous, watch)?;
                shell.answer = json::object([
                    ("version", Value::Int(RESULTS_VERSION)),
                    ("job", Value::Int(session.base as i64)),
                    ("state", Value::String("loading".into())),
                ])
                .canonical();
                shell.research.session = Some(session);
                Ok(())
            })();
            report_refused(shell, "research.open", res)
        })
    }
}

/// Closes the open research session, cancelling any running research job, waiting for its worker thread and releasing
/// its journal lock. The solving session is untouched.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_close(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let res = (|| {
                let session = shell.research.session.take().ok_or_else(unavailable)?;
                drop(session);
                shell.answer =
                    json::object([("version", Value::Int(RESULTS_VERSION)), ("open", Value::Bool(false))]).canonical();
                Ok(())
            })();
            report_refused(shell, "research.close", res)
        })
    }
}

/// Grants the file at `path` (UTF-8) for reading under the logical archive name `name` (UTF-8) in the research
/// session's own file grant. Returns {version, name, job, research, state: loading}.
/// Poll status.grants[name]: `sha256` is the file that the name stands for, beside `state` ready, error or cancelled. A
/// replacement that failed or was cancelled keeps the earlier file, so its digest stands beside the error's code, and
/// `detail` says why it failed; null says that the name holds no file. A corpus manifest that is ready also has `lists`:
/// the archive's names, by which an import pairs the files granted for reading with the manifest's entries.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `name` and `path` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_grant_read(
    handle: *mut ShellHost,
    name: *const u8,
    name_len: usize,
    path: *const u8,
    path_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let res = (|| {
                let name = utf8(name, name_len, "grant name")?;
                let path = Path::new(utf8(path, path_len, "grant path")?);
                let session = shell.research.session_mut()?;
                let path = std::path::absolute(path).map_err(|e| (M6H_E_INVALID_ARGUMENT, e.to_string()))?;
                shell.answer = session.grant(name, Work::Read(name.to_owned(), path))?.canonical();
                Ok(())
            })();
            report_refused(shell, "research.grant.read", res)
        })
    }
}

/// Grants the file at `path` (UTF-8) for writing under the logical name `name` (UTF-8) in the research session's own
/// file grant. Nothing is written until an export row runs; earlier answers become stale. [`crate::m6h_answer`] gives
/// `{"version", "name", "job", "research", "state"}`. The destination is bound before returning.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `name` and `path` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_grant_write(
    handle: *mut ShellHost,
    name: *const u8,
    name_len: usize,
    path: *const u8,
    path_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let res = (|| {
                let name = utf8(name, name_len, "grant name")?;
                let path = Path::new(utf8(path, path_len, "grant path")?);
                let session = shell.research.session_mut()?;
                let grant = Grant::new()
                    .write_checked(name, path, native::check, native::guard)
                    .map_err(|e| (M6H_E_HOST, format!("{}: {e}", cmd_code::NOT_GRANTED)))?;
                shell.answer = session.grant(name, Work::Write(name.to_owned(), grant))?.canonical();
                Ok(())
            })();
            report_refused(shell, "research.grant.write", res)
        })
    }
}

/// Reads the research panel's availability table ([`panel::palette`]) without starting a job. [`crate::m6h_answer`]
/// gives `{"version", "revision", "generation", "entries"}`, each entry `{"row", "available", "code"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_palette(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let session = shell.research.session_mut()?;
            let layer = session
                .opened
                .as_ref()
                .unwrap()
                .layer
                .try_lock()
                .map_err(|_| (M6H_E_HOST, cmd_code::LANE_FULL.to_owned()))?;
            let availability = panel::palette(&layer);
            drop(layer);
            let computed = c600_command::Binding::Computed;
            let entries: Vec<Value> = ROWS
                .iter()
                .map(|row| row.id)
                .chain(H08_ROWS)
                .map(|id| match availability.answer(id, &computed) {
                    Some(Ok(())) => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(true)),
                        ("code", Value::Null),
                    ]),
                    Some(Err(code)) => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(false)),
                        ("code", Value::String(code.to_owned())),
                    ]),
                    None => json::object([
                        ("row", Value::String(id.to_owned())),
                        ("available", Value::Bool(false)),
                        ("code", Value::String(cmd_code::UNKNOWN_ROW.to_owned())),
                    ]),
                })
                .collect();
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("revision", availability.revision.to_json()),
                ("generation", Value::Int(availability.generation as i64)),
                ("entries", Value::Array(entries)),
            ])
            .canonical();
            Ok(())
        })
    }
}

/// Invokes one of the built research rows (`row`, UTF-8) with JSON object arguments `args` (UTF-8; null/empty
/// for `{}`) in the research session and schedules its job off the frame thread. Returns immediately without waiting
/// for the job. `*out_job` receives the research job ID (or 0 if refused by the layer). [`crate::m6h_answer`] gives
/// the layer's receipt JSON. Rows that are not built or belong to the solving session are refused with
/// [`M6H_E_HOST`] and a plain sentence.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` and `args` point to their readable bytes (`args` may
/// be null with length 0); `out_job` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_invoke(
    handle: *mut ShellHost,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
) -> i32 {
    if out_job.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            out_job.write(0);
            let mut op = "research.invoke";
            let res = (|| {
                let row = utf8(row, row_len, "research row")?;
                op = row;
                let args = match (args.is_null(), args_len) {
                    (true, 0) => json::object([]),
                    _ => json::parse(utf8(args, args_len, "research arguments")?.as_bytes())
                        .ok()
                        .filter(|value| value.as_object().is_some())
                        .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "the research arguments are no JSON object".to_owned()))?,
                };
                let session = shell.research.session_mut()?;
                let open = session.opened.as_mut().unwrap();
                let mut layer = open.layer.try_lock().map_err(|_| (M6H_E_HOST, cmd_code::LANE_FULL.to_owned()))?;
                classify_row(&layer, row)?;
                let mut receipt = panel::invoke(&mut open.shell, &mut layer, row, &value_to_fp5(&args)?)
                    .map_err(|e| (M6H_E_HOST, format!("{}: {}", e.code, e.detail)))?;
                let program = receipt.job.and_then(|_| layer.take_program_job());
                drop(layer);
                if let Some(program) = program {
                    let id = session.enqueue(
                        Work::Row(program),
                        receipt.command.clone(),
                        receipt.request.clone(),
                        Some(row.to_owned()),
                    )?;
                    receipt.job = Some(id);
                    receipt.status = Status::Running(id);
                    out_job.write(id);
                } else if session.ev_opening != 0 {
                    if let Status::Refused(ref e) | Status::Failed(ref e) = receipt.status {
                        crate::evidence::research_refused(session.ev_opening, row, e.code);
                    }
                }
                session.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt.clone());
                shell.answer = receipt.to_json().canonical();
                Ok(())
            })();
            report_refused(shell, op, res)
        })
    }
}

/// Reads a research invocation's current D2 state and answer without blocking ([`panel::Host::read`]). Every completed
/// answer is bound to the command revision and research-data digest it was computed at; if either has changed, `state`
/// is `"stale"` (never `"current"`). [`crate::m6h_answer`] gives `{"version", "status", "state", "job", "code",
/// "detail", "at", "research_moved", "current_revision", "current_research", "answer"}`; `detail` says why a job was
/// refused or failed, which file that is about, and what could not be taken back.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `command` and `request` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_read(
    handle: *mut ShellHost,
    command: *const u8,
    command_len: usize,
    request: *const u8,
    request_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let res = (|| {
                let command = utf8(command, command_len, "command ID")?;
                let request = utf8(request, request_len, "request digest")?;
                let session = shell.research.session_mut()?;
                let Some(receipt) = session.receipts.get(&(command.to_owned(), request.to_owned())).cloned() else {
                    return Err((
                        M6H_E_HOST,
                        format!("{}: the research session holds no receipt for `{command}`", cmd_code::RESULT_GONE),
                    ));
                };
                let read = session.read(&receipt);
                if session.ev_opening != 0 {
                    let (ev_id, row_name) = session
                        .ev_by_cmd
                        .get(&(command.to_owned(), request.to_owned()))
                        .map_or((0, ""), |(id, name)| (*id, name.as_str()));
                    let look = match &read.state {
                        D2::Current => 0,
                        D2::Empty => 1,
                        D2::Loading { .. } => 2,
                        D2::Busy { .. } => 3,
                        D2::Stale { .. } => 4,
                        D2::Error { .. } => 5,
                    };
                    let (primary, order, actions) = evidence_summary(row_name, read.answer.as_ref());
                    if look != 2 || session.ev_loading_read.insert(ev_id) {
                        crate::evidence::research_read(
                            session.ev_opening, ev_id, row_name, &session.research_digest, primary, look, order, actions,
                        );
                    }
                }
                shell.answer = read_json(&read, &receipt, session).canonical();
                Ok(())
            })();
            report_refused(shell, "research.read", res)
        })
    }
}

/// Reads the research session's current state without blocking: whether it is open, its profile, revision, research
/// data digest, reopen restoration summary, live job count, and the last valid result recorded per row. A new session
/// beside which another creation has begun and not ended names those folders in `unfinished_folders`; nothing removes them.
/// `state` is closed, loading, open, cancelled, error, or uncertain with the code `m6h:research.open_uncertain`: nobody
/// can say then whether the new session was made, and `message` names both folders in which to look.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_research_status(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            pump(&mut shell.research).map_err(|e| (M6H_E_HOST, e.message))?;
            let session = shell.research.session.as_ref();
            let open = session.and_then(|s| s.opened.as_ref());
            let mut last_valid = BTreeMap::new();
            if let (Some(session), Some(open)) = (session, open) {
                for (name, job) in &session.last_valid {
                    let Some(row) = session.results.iter().find(|r| r.job == *job && r.value.is_some()) else {
                        continue;
                    };
                    let revision = row.revision.as_ref().unwrap();
                    last_valid.insert(
                        name.clone(),
                        json::object([
                            ("command", Value::String(row.command.clone())),
                            ("request", Value::String(row.request.clone())),
                            ("job", Value::Int(*job as i64)),
                            ("digest", Value::String(row.digest.clone())),
                            ("revision", revision.to_json()),
                            ("research", Value::String(row.state.clone())),
                            ("stale", Value::Bool(*revision != open.revision || row.state != session.research_digest)),
                        ]),
                    );
                }
            }
            let (state, code, message) = session.map_or(("closed", Value::Null, Value::Null), Session::told);
            let mut answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("open", Value::Bool(open.is_some())),
                ("state", Value::String(state.into())),
                ("code", code),
                ("message", message),
                ("job", session.map_or(Value::Null, |s| Value::Int(s.base as i64))),
                ("profile", open.map_or(Value::Null, |_| Value::String("research".into()))),
                ("revision", open.map_or(Value::Null, |o| o.revision.to_json())),
                (
                    "research",
                    session
                        .filter(|_| open.is_some())
                        .map_or(Value::Null, |s| Value::String(s.research_digest.clone())),
                ),
                ("restored", open.map_or(Value::Null, |o| o.restored.clone())),
                ("live_jobs", Value::Int(session.map_or(0, |s| s.live_jobs().len() as i64))),
                ("grants", Value::Object(session.map_or_else(BTreeMap::new, |s| s.grants.clone()))),
                ("last_valid", Value::Object(last_valid)),
            ]);
            if let (Some(open), Value::Object(fields)) = (open.filter(|o| !o.unfinished.is_empty()), &mut answer) {
                let folders = open.unfinished.iter().map(|folder| Value::String(folder.to_string_lossy().into_owned()));
                fields.insert("unfinished_folders".to_owned(), Value::Array(folders.collect()));
            }
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "../../../../rust/c600-session/tests/walk/mod.rs"]
mod walk;

#[cfg(test)]
mod tests {
    use super::walk::{tree, unfinished, Walk};
    use super::*;
    use c600_session::disk::FsDisk;
    use c600_session::fresh::{watch, Step};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("c600-research-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// What the tests open a session with.
    struct Opener {
        gate: overlay::Gate,
        assets: PathBuf,
        cache: OnceLock<Loaded>,
    }

    impl Opener {
        fn new() -> Opener {
            let assets = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap().join("assets");
            let gate = overlay::checkout_gate().unwrap_or_else(|e| panic!("{e}"));
            Opener { gate, assets, cache: OnceLock::new() }
        }

        fn with(&self, folder: &Path, reopen: bool, ticket: &Ticket) -> Result<(), String> {
            let opened = open(&self.gate, &self.assets, &self.cache, folder, reopen, ticket);
            opened.map(drop).map_err(|(_, why)| why)
        }

        fn open(&self, folder: &Path, reopen: bool) -> Result<(), String> {
            let ticket = Ticket::new(1);
            assert!(ticket.start());
            self.with(folder, reopen, &ticket)
        }
    }

    /// A session whose worker, once it has a job, does what `ends` says: it dies, or it goes when it is told to.
    #[cfg(windows)]
    fn worked(dies: bool) -> Session {
        let base = NEXT_OPEN.fetch_add(1, Ordering::Relaxed) << 32;
        let (to, inbox) = channel::<(Ticket, Work)>();
        let (out, from) = channel();
        let thread = std::thread::spawn(move || {
            let job = inbox.recv();
            assert!(!dies || job.is_err(), "on purpose");
            let _ = inbox.recv();
            drop(out);
        });
        let ev_opening = crate::evidence::research_open(false);
        let opening = Ticket::new(base);
        assert!(opening.start() && opening.publish(true));
        Session {
            base,
            next: base + 1,
            to: Some(to),
            from,
            thread: Some(thread),
            opening,
            failure: None,
            opened: None,
            live: BTreeMap::new(),
            published: BTreeSet::new(),
            grants: BTreeMap::new(),
            receipts: BTreeMap::new(),
            answers: BTreeMap::new(),
            results: VecDeque::new(),
            last_valid: BTreeMap::new(),
            reproduced: false,
            research_digest: String::new(),
            ev_opening,
            ev_jobs: BTreeMap::new(),
            ev_by_cmd: BTreeMap::new(),
            ev_loading_read: BTreeSet::new(),
        }
    }

    /// A second name and a link stay refused; a file that a synchronising program keeps is one file.
    #[test]
    fn a_file_of_a_synchronised_folder_is_one_file() {
        const REPARSE_POINT: u32 = 0x400;
        for (names, attributes, tag, one) in [
            (1, 0x20, 0, true),
            (2, 0x20, 0, false),
            (1, 0x20 | REPARSE_POINT, 0x9000_601A, true),
            (2, 0x20 | REPARSE_POINT, 0x9000_601A, false),
            (1, 0x20 | REPARSE_POINT, 0xA000_000C, false),
            (1, 0x10 | REPARSE_POINT, 0xA000_0003, false),
        ] {
            assert_eq!(super::one_file(names, attributes, tag), one, "{names} {attributes:#x} {tag:#x}");
        }
    }

    /// The program of the next test, with a record of its own.
    #[cfg(windows)]
    #[test]
    fn recorded_workers() {
        crate::evidence::tests::own_program("recorded_workers", || {
            let read = |name: &str| Work::Read(name.to_owned(), PathBuf::from("nowhere"));
            // The window asks what became of the work after the worker died, and closes the session then.
            let mut session = worked(true);
            session.enqueue(read("a"), "a".into(), String::new(), None).unwrap();
            while session.pump().is_ok() {
                std::thread::yield_now();
            }
            assert!((0..3).all(|_| session.pump().is_err()));
            drop(session);
            // The session is closed before anybody asks.
            let mut session = worked(true);
            session.enqueue(read("b"), "b".into(), String::new(), None).unwrap();
            while !session.thread.as_ref().unwrap().is_finished() {
                std::thread::yield_now();
            }
            drop(session);
            // Nothing died: the session is closed while it works.
            let mut session = worked(false);
            session.enqueue(read("c"), "c".into(), String::new(), None).unwrap();
            drop(session);
        });
    }

    /// Never: the work of a worker that died is told as cancelled, or a record that says how it ended counts as lost.
    #[cfg(windows)]
    #[test]
    fn a_worker_that_died_did_not_cancel_its_work() {
        let rows = crate::evidence::tests::own_rows("research::tests::recorded_workers", None);
        let of = |kind: &str, name: &str| {
            let mine = rows.iter().filter(|row| row.get("kind").and_then(Value::as_str) == Some(kind));
            mine.map(|row| row.get(name).unwrap().canonical()).collect::<Vec<_>>()
        };
        assert_eq!(of("rend", "fate"), [r#""unknown_outcome""#, r#""unknown_outcome""#, r#""cancelled""#]);
        assert_eq!((of("rclose", "opening").len(), of("stop", "lost")), (3, vec!["0".to_owned()]));
    }

    type OnSync = Box<dyn FnMut(&str) -> io::Result<()> + Send>;
    /// Tells its function of every sync, after the bytes were written, and fails when that does.
    struct Watched(FsDisk, OnSync);
    impl Disk for Watched {
        fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
            self.0.read(name)
        }
        fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
            self.0.append(name, bytes)
        }
        fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
            self.0.create(name, bytes)
        }
        fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
            self.0.truncate(name, len)
        }
        fn sync(&mut self, name: &str) -> io::Result<()> {
            (self.1)(name)?;
            self.0.sync(name)
        }
        fn lock(&mut self) -> io::Result<()> {
            self.0.lock()
        }
    }

    /// NEW-2: an existing journal, its torn tail included, is put back when its extension fails half way.
    #[test]
    fn an_existing_journal_is_put_back_when_its_extension_fails() {
        let dir = scratch("existing");
        let mut disk = FsDisk::new(&dir).unwrap();
        disk.lock().unwrap();
        disk.create(JOURNAL, b"whole torn").unwrap();
        let mut first = true;
        let fails = move |_: &str| if std::mem::take(&mut first) { Err(io::Error::other("no sync")) } else { Ok(()) };
        let mut held = Held::new(Box::new(Watched(disk, Box::new(fails))));
        held.truncate(JOURNAL, 6).unwrap();
        held.append(JOURNAL, b"epoch").unwrap();
        assert_eq!(held.read(JOURNAL).unwrap().unwrap(), b"whole epoch");
        assert_eq!(std::fs::read(dir.join(JOURNAL)).unwrap(), b"whole torn");
        assert!(held.commit(&dir).is_err());
        assert_eq!(std::fs::read(dir.join(JOURNAL)).unwrap(), b"whole torn");
        // The lock is free again although the held disk still lives.
        let mut disk = FsDisk::new(&dir).unwrap();
        disk.lock().unwrap();
        drop(disk);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// W14: a session that is opened again, or a new one that gets its first words, on a disk that has no room. The refusal
    /// has the store's code in front and the system's own words, also when the journal cannot be put back; the session's
    /// journal is as it was where it can be.
    #[test]
    fn a_research_session_on_a_full_disk_says_so() {
        const FULL: &str = "KN4:resource_limit.disk_full: the research session was not written: no storage space";
        let dir = scratch("full");
        for back in [true, false] {
            let _ = std::fs::remove_file(dir.join(JOURNAL));
            let mut disk = FsDisk::new(&dir).unwrap();
            disk.create(JOURNAL, b"old").unwrap();
            let mut first = true;
            let full = move |_: &str| match std::mem::take(&mut first) || !back {
                true => Err(io::ErrorKind::StorageFull.into()),
                false => Ok(()),
            };
            let mut held = Held::new(Box::new(Watched(disk, Box::new(full))));
            held.append(JOURNAL, b" new").unwrap();
            let (code, why) = held.commit(&dir).unwrap_err();
            assert_eq!(code, M6H_E_SESSION);
            let rest = why.strip_prefix(FULL).unwrap_or_else(|| panic!("{why}"));
            assert_eq!(rest.is_empty(), back, "{why}");
            assert_eq!(why.matches("KN4:").count(), 1, "{why}");
            if back {
                assert_eq!(std::fs::read(dir.join(JOURNAL)).unwrap(), b"old");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P8-18: a cancel that comes while a job is being published is told just that, and never that it is too late: the
    /// publication can still fail, as this one does.
    #[test]
    fn a_cancel_during_a_publication_is_not_told_its_outcome() {
        let dir = scratch("publishing");
        let mut disk = FsDisk::new(&dir).unwrap();
        disk.create(JOURNAL, b"old").unwrap();
        let (began, begun) = channel();
        let (go, wait) = channel::<()>();
        let fails = move |_: &str| {
            let _ = began.send(());
            let _ = wait.recv();
            Err(io::Error::other("no sync"))
        };
        let mut held = Held::new(Box::new(Watched(disk, Box::new(fails))));
        held.append(JOURNAL, b" new").unwrap();

        let gate = overlay::checkout_gate().unwrap_or_else(|e| panic!("{e}"));
        let (none, cache) = (dir.join("none"), Arc::default());
        let mut session = Session::start(gate, PathBuf::new(), cache, none, true, None, Arc::default()).unwrap();
        let ticket = Ticket::new(7);
        let row = JobRow {
            owner: M6H_JOB_RESEARCH,
            job: 7,
            command: String::new(),
            request: String::new(),
            row: None,
            running: true,
            progress: None,
        };
        session.live.insert(7, Job { ticket: ticket.clone(), row });
        assert!(ticket.start() && ticket.publish(true));
        let folder = dir.clone();
        let commit = std::thread::spawn(move || held.commit(&folder).inspect_err(|_| ticket.fail()).is_err());
        begun.recv().unwrap();
        assert_eq!(session.cancel(7).unwrap_err().code, "m6h:job.publishing");
        drop(go);
        assert!(commit.join().unwrap());
        assert_eq!(session.cancel(7).unwrap_err().code, JOB_NOT_LIVE);
        assert_eq!(std::fs::read(dir.join(JOURNAL)).unwrap(), b"old");
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Rules 1 to 6 on a session of research: every step of its making fails, stops or meets somebody else.
    #[test]
    fn every_step_of_a_new_session_can_fail_stop_or_meet_somebody_else() {
        let dir = scratch("walk");
        let above = dir.join("above");
        let place = above.join("session");
        let opener = std::rc::Rc::new(Opener::new());
        let rival = opener.clone();
        let walk = Walk {
            prepare: &|| drop(std::fs::remove_dir_all(&above)),
            make: &|| opener.open(&place, false),
            rival: std::rc::Rc::new(move |place: &Path| rival.open(place, false)),
            opens: &|place| {
                opener.open(place, true)?;
                for (name, bytes) in files::first_indexes() {
                    assert_eq!(std::fs::read(place.join(RESEARCH_SUBDIR).join(name)).unwrap(), bytes);
                }
                Ok(())
            },
            still: &|_| (),
            nested: false,
            steps: "Barrier 5, Check 4, File 6, Folder 5, Open 1, Publish 1, Sync 7, Write 6",
            part: (0, 1),
        };
        walk.walk();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cancel at every step either wins, and nothing is left of the session, or it comes too late, and the session is
    /// open: also after the rename, and while the session is attached.
    #[test]
    fn a_cancel_wins_until_right_before_the_rename() {
        let dir = scratch("cancel");
        let folder = dir.join("above/session");
        let opener = Opener::new();
        let mut won_at = Vec::new();
        for n in 1.. {
            let ticket = Ticket::new(1);
            assert!(ticket.start());
            let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let (seen, stop) = (steps.clone(), ticket.clone());
            watch(Some(Box::new(move |step, _| {
                let won = seen.borrow().len() + 1 == n && stop.cancel();
                seen.borrow_mut().push((step, won));
                Ok(())
            })));
            let made = opener.with(&folder, false, &ticket);
            watch(None);
            let steps = steps.borrow();
            let Some((step, won)) = steps.get(n - 1) else { break };
            assert_eq!(made, if *won { Err(cmd_code::BY_USER.to_owned()) } else { Ok(()) }, "{n} {step:?}");
            if *won {
                assert_eq!(tree(&dir), BTreeMap::new(), "{n} {step:?}");
            }
            won_at.push((*step, *won));
            let _ = std::fs::remove_dir_all(dir.join("above"));
        }
        let publish = won_at.iter().position(|(step, _)| *step == Step::Publish).unwrap();
        assert!(publish > 20 && publish + 1 < won_at.len(), "{won_at:?}");
        assert!(won_at.iter().enumerate().all(|(at, (_, won))| *won == (at < publish)), "{won_at:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Another program that has a file of the new session open holds the rename up on Windows. A cancel is too late then.
    #[cfg(windows)]
    #[test]
    fn a_cancel_while_the_rename_is_held_up_is_too_late() {
        let dir = scratch("held-up");
        let folder = dir.join("session");
        let opener = Opener::new();
        for ends in [true, false] {
            let ticket = Ticket::new(1);
            assert!(ticket.start());
            let retried = std::rc::Rc::new(std::cell::Cell::new(0));
            let (seen, stop, parent, mut held) = (retried.clone(), ticket.clone(), dir.clone(), None);
            watch(Some(Box::new(move |step, _| {
                match step {
                    Step::Publish => held = Some(std::fs::File::open(unfinished(&parent)[0].join(JOURNAL)).unwrap()),
                    Step::Retry => {
                        seen.set(seen.get() + 1);
                        assert!(held.is_none() || !stop.cancel());
                        if ends && seen.get() == 3 {
                            held = None;
                        }
                    }
                    _ => {}
                }
                Ok(())
            })));
            let made = opener.with(&folder, false, &ticket);
            watch(None);
            assert!(retried.get() > 2, "{}", retried.get());
            assert_eq!(made.is_ok(), ends, "{made:?}");
            assert_eq!(ticket.phase(), if ends { PUBLISHING } else { FAILED });
            assert_eq!(folder.join(JOURNAL).exists(), ends);
            let _ = std::fs::remove_dir_all(&folder);
            for left in unfinished(&dir) {
                std::fs::remove_dir_all(left).unwrap();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The answer to a cancel, and the text, of an opening that was published and not opened.
    #[test]
    fn a_session_that_was_published_and_not_opened_is_told_as_published() {
        let dir = scratch("not-open");
        let folder = dir.join("session");
        let opener = Opener::new();
        let ticket = Ticket::new(1);
        assert!(ticket.start());
        watch(Some(Box::new(|step, _| match step {
            Step::Open => Err(io::Error::other("injected")),
            _ => Ok(()),
        })));
        let why = opener.with(&folder, false, &ticket).unwrap_err();
        watch(None);
        assert!(why.contains("was made, but it is not open") && why.contains("injected"), "{why}");
        assert!(why.contains(folder.to_str().unwrap()), "{why}");
        assert_eq!(ticket.phase(), PUBLISHING);
        assert!(!ticket.cancel());
        opener.open(&folder, true).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P8-61: a rename that says it failed, and after which the folder that was built is gone, may have worked. The
    /// opening is then listed neither as published nor as cancelled nor as live, and says where to look.
    #[test]
    fn an_opening_of_which_nobody_knows_the_end_is_told_as_that() {
        let dir = scratch("uncertain");
        let folder = dir.join("session");
        let opener = Opener::new();
        let gate = overlay::checkout_gate().unwrap_or_else(|e| panic!("{e}"));
        let (none, cache) = (dir.join("none"), Arc::default());
        let mut session = Session::start(gate, PathBuf::new(), cache, none, true, None, Arc::default()).unwrap();
        // The worker's part is played here, where the steps can be watched.
        let ticket = Ticket::new(session.base);
        assert!(ticket.start());
        session.opening = ticket.clone();
        session.live.get_mut(&ticket.id).unwrap().ticket = ticket.clone();
        let (out, from) = channel();
        session.from = from;
        let built = std::rc::Rc::new(std::cell::RefCell::new(PathBuf::new()));
        let (parent, place, seen) = (dir.clone(), folder.clone(), built.clone());
        watch(Some(Box::new(move |step, _| {
            if step != Step::Publish {
                return Ok(());
            }
            *seen.borrow_mut() = unfinished(&parent).remove(0);
            std::fs::rename(&*seen.borrow(), &place).unwrap();
            Err(io::Error::other("injected"))
        })));
        let made = open(&opener.gate, &opener.assets, &opener.cache, &folder, false, &ticket);
        watch(None);
        out.send(Snapshot::Open(Err(made.err().expect("nobody can say that it was made")))).unwrap();
        session.pump().unwrap();

        assert!(!session.published.contains(&ticket.id) && session.live_jobs().is_empty());
        let refusal = session.cancel(ticket.id).unwrap_err();
        assert_eq!(refusal.code, "m6h:job.uncertain");
        assert!(refusal.message.contains("not certain") && refusal.message.contains("where to look"));
        assert!(session.ended(), "the next opening needs no close");
        let (state, code, message) = session.told();
        assert_eq!((state, code.as_str()), ("uncertain", Some("m6h:research.open_uncertain")));
        let why = message.as_str().unwrap();
        assert!(why.contains("not certain") && why.contains("injected"), "{why}");
        assert!(why.contains(folder.to_str().unwrap()) && why.contains(built.borrow().to_str().unwrap()), "{why}");
        // Here it was made.
        opener.open(&folder, true).unwrap();
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P8-17: of two openers of one new folder exactly one gets it, and its session is whole and reopens.
    #[test]
    fn one_of_two_openers_gets_a_new_folder() {
        let dir = scratch("two");
        let opener = Opener::new();
        loaded(&opener.assets, &opener.cache).unwrap();
        for round in 0..20 {
            let folder = dir.join(format!("race-{round}/session"));
            let gate = std::sync::Barrier::new(2);
            let one = || {
                gate.wait();
                opener.open(&folder, false)
            };
            let made = std::thread::scope(|scope| {
                let (a, b) = (scope.spawn(one), scope.spawn(one));
                [a.join().unwrap(), b.join().unwrap()]
            });
            assert_eq!(made.iter().filter(|made| made.is_ok()).count(), 1, "{made:?}");
            assert_eq!(unfinished(folder.parent().unwrap()), [] as [PathBuf; 0]);
            opener.open(&folder, true).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
