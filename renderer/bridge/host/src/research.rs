//! The research session (K2's package P8): a separate session with the research profile in the same process.
//!
//! - The session owns its own [`JournalStore`] on its own disk in the folder the caller names (P2 owns lifecycle folder
//!   placement later), its own [`CommandLayer`] with [`Profile::Research`], [`panel::table`], its own per-launch
//!   [`Secret`], [`Shell`], [`Grant`], [`panel::Host`], and off-thread worker. Nothing of it crosses to or from the
//!   solver's session (`ShellHost::turns`, its keys, tokens, words, previews, jobs or receipts).
//! - [`panel::Host::serve`]'s profile check (`Profile::Research`) is not relaxed: reopening a solving session folder
//!   here is refused with `LG3:capability.grant_mismatch`, and so is a folder inside another session's. The solver's
//!   session refuses a research one the same way ([`check_solving`]).
//! - A new session of either kind takes its folder before anything slow and gives it back if nothing comes of it
//!   ([`c600_session::fresh`]). It exists, and an existing one is written ([`Held`]), only once everything else is done
//!   and no cancel can win any more.
//! - The eleven built rows ([`panel::ROWS`]) run off the frame thread as jobs with cooperative cancellation; earlier
//!   valid results stay until a newer run completes. Each answer carries its command revision and research-data
//!   digest, and is marked stale whenever either moves. Rows that are not built say so plainly; solving and Jumble
//!   rows are refused here so research stays apart from solving Jumble.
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
    Arc, Mutex, MutexGuard, OnceLock,
};
use std::thread::JoinHandle;

use c600_command::{
    code as cmd_code, CancelReason, CommandLayer, Profile, ProgramJob, Receipt, Revision, Secret, Shell, Status,
    JOB_STOP_ROW,
};
use c600_kernel::json::{self, Value};
use c600_research::panel::files::{self, MARKER};
use c600_research::panel::{self, Grant, Host, Loaded, Read, ANSWERS, D2, H08_ROWS, ROWS};
use c600_research::Cancel;
use c600_session::command_store::SessionDisk;
use c600_session::disk::{Disk, LOCK};
use c600_session::fresh::there;
use c600_session::persist::codec::Json as Fp5;
use c600_session::{refuse_unfinished, Fresh, JournalStore};

use crate::results::{JobRow, Refusal, ResultRow, M6H_JOB_RESEARCH, RESULTS, RESULTS_VERSION, VALUES};
use crate::{lifecycle, utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};

const RESEARCH_SUBDIR: &str = "research";
const JOURNAL: &str = "journal";
const WORKER_STOPPED: &str = "m6h:research.worker_stopped";
const JOB_NOT_LIVE: &str = "m6h:job.not_live";
const JOB_PUBLISHING: &str = "m6h:job.publishing";
const TOO_LATE: &str = "m6h:job.too_late";
const GRANT_MISMATCH: &str = "LG3:capability.grant_mismatch";

type Layer = CommandLayer<JournalStore>;
type Shared = Arc<Mutex<Layer>>;

// Each opening gets a new block, disjoint from the small solve IDs and exact in JSON.
static NEXT_OPEN: AtomicU64 = AtomicU64::new(1 << 16);

/// An ID from the operating system's random source, never a launch secret.
fn new_identity() -> Result<String, Failure> {
    Ok(format!("research-{}", &lifecycle::id()?[..32]))
}

/// The session and the profile that a journal's first frame names, if that frame is whole.
fn first_frame(journal: &[u8]) -> Option<(String, Profile)> {
    let n = u32::from_le_bytes(journal.get(..4)?.try_into().ok()?) as usize;
    let scan = c600_session::journal::scan(journal.get(..n.checked_add(8 + 32)?)?);
    let payload = scan.payloads.first()?;
    let first = json::parse(payload).ok()?;
    let text = |key: &str| first.get(key).and_then(Value::as_str);
    if first.canonical().as_bytes() != payload
        || text("record") != Some("command_session")
        || text("format") != Some(c600_session::command_store::FORMAT)
    {
        return None;
    }
    let profile = match (first.as_object()?.len(), first.get("profile")) {
        (7, None) => Profile::Solving,
        (8, Some(v)) => Profile::from_name(v.as_str()?)?,
        _ => return None,
    };
    Some((text("session")?.to_owned(), profile))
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

/// What the session in `dir` is, whatever else of it is missing: its marker or its journal's first frame makes it
/// research. None when neither says.
fn kind(dir: &Path) -> io::Result<Option<Profile>> {
    let journal = dir.join(JOURNAL);
    if there(&dir.join(MARKER))? {
        Ok(Some(Profile::Research))
    } else if journal.is_file() {
        let unread = |e: io::Error| io::Error::new(e.kind(), format!("`{}` does not read: {e}", journal.display()));
        Ok(first_frame(&std::fs::read(&journal).map_err(unread)?).map(|(_, profile)| profile))
    } else {
        Ok(None)
    }
}

/// Refuses a folder for the solver's session that lies inside a research session's, at any depth, or inside one that
/// does not tell what it is.
pub(crate) fn outside_research(folder: &Path) -> io::Result<()> {
    for dir in files::enclosing_sessions(folder)? {
        let kind = match kind(&dir)? {
            Some(Profile::Research) => "a research session's folder",
            // Without a lock and objects, a file that is only called journal is no session.
            None if there(&dir.join(LOCK))? || there(&dir.join("objects"))? => {
                "a session's folder whose journal does not say which kind it is"
            }
            _ => continue,
        };
        return Err(io::Error::other(format!("{GRANT_MISMATCH}: the folder lies inside {kind}")));
    }
    Ok(())
}

/// Refuses a session on `disk` that is not a solving one, or that has the marker of research, with nothing written.
pub(crate) fn check_solving(disk: &mut dyn Disk) -> Result<(), String> {
    checked_session(disk, Profile::Solving).map_err(|(_, why)| format!("the journal: {why}"))?;
    unmarked(disk)
}

/// Refuses a session on `disk` that has the marker of research: whatever its journal says, it is no solve.
pub(crate) fn unmarked(disk: &mut dyn Disk) -> Result<(), String> {
    match disk.read(MARKER) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!("{GRANT_MISMATCH}: the folder has a research session's marker")),
        Err(e) => Err(format!("`{MARKER}`: {e}")),
    }
}

/// Refuses a folder for a research session that lies inside another session's.
fn outside_sessions(folder: &Path) -> io::Result<()> {
    if !files::enclosing_sessions(folder)?.is_empty() {
        let why = format!("{GRANT_MISMATCH}: the folder lies inside another session's folder");
        return Err(io::Error::other(why));
    }
    Ok(())
}

/// Where a session opens: the folder of a new one, which is being made, or an existing one's disk.
enum Place {
    New(Fresh),
    Old(Held),
}

impl Place {
    /// The new session exists from here on, or the existing one has its additions; after a failure it is as it was.
    fn commit(self, folder: &Path) -> Result<(), Failure> {
        match self {
            Place::New(fresh) => fresh.finish().map_err(failed),
            Place::Old(held) => held.commit(folder),
        }
    }

    /// Nothing came of the opening: `why`, and what of a new session could not be taken back.
    fn fail(self, why: String) -> String {
        match self {
            Place::New(fresh) => fresh.fail(why),
            Place::Old(_) => why,
        }
    }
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
        let written = outside_sessions(folder).map_err(failed).and_then(|()| {
            state.extend(&files).map_err(|e| (M6H_E_SESSION, format!("the research session was not written: {e}")))
        });
        if written.is_err() {
            state.disk = None;
        }
        written
    }
}

fn failed(e: io::Error) -> Failure {
    (M6H_E_SESSION, e.to_string())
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
                Err(undo) => io::Error::other(format!("{e}, and its journal could not be put back: {undo}")),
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
        let _ = self.phase.compare_exchange(PUBLISHING, FAILED, Ordering::AcqRel, Ordering::Acquire);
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
}
enum Snapshot {
    Open(Result<Opened, Failure>),
    Grant { job: u64, name: String, digest: String, answer: Value },
    Row { job: u64, receipt: Receipt, revision: Revision, digest: String, answer: Option<Fp5>, value: Option<Value> },
}

type Ready = (Opened, Host<'static>, Shell);

/// Opens the session, unless a cancel comes before its commit.
fn open(
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    reopen: bool,
    ticket: &Ticket,
) -> Result<Ready, Failure> {
    let result = load(assets, cache, folder, reopen, ticket);
    if !ticket.publish(result.is_ok()) {
        let by_user = cmd_code::BY_USER.to_owned();
        return Err((M6H_E_HOST, result.map_or_else(|(_, why)| why, |(_, place)| place.fail(by_user))));
    }
    let (ready, place) = result?;
    place.commit(folder).inspect_err(|_| ticket.fail())?;
    Ok(ready)
}

/// Prepares the session: the caller commits the place it gets back. An existing session is not written before that.
fn load(
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    reopen: bool,
    ticket: &Ticket,
) -> Result<(Ready, Place), Failure> {
    if ticket.stop.is_cancelled() {
        return Err((M6H_E_HOST, cmd_code::BY_USER.to_owned()));
    }
    refuse_unfinished(folder).map_err(failed)?;
    outside_sessions(folder).map_err(|e| (M6H_E_HOST, e.to_string()))?;
    let (place, id) = if reopen {
        if !folder.join("objects").is_dir() || !folder.join("journal").is_file() || !folder.join("lock").is_file() {
            return Err((M6H_E_SESSION, "incomplete research session folder".to_owned()));
        }
        let disk = SessionDisk::existing(folder).map_err(|e| (M6H_E_SESSION, format!("{}: {}", e.code, e.detail)))?;
        let mut disk = Held::new(Box::new(disk));
        let id = checked_session(&mut disk, Profile::Research)?;
        if disk.read(MARKER).ok().flatten().as_deref() != Some(id.as_bytes()) {
            return Err((M6H_E_SESSION, "research session identity missing or inconsistent".into()));
        }
        (Place::Old(disk), id)
    } else {
        let id = new_identity()?;
        (Place::New(Fresh::start(folder, outside_sessions).map_err(failed)?), id)
    };
    match build(assets, cache, folder, &place, &id, ticket) {
        Ok(ready) => Ok((ready, place)),
        Err((code, why)) => Err((code, place.fail(why))),
    }
}

/// The session `id` on `place`.
fn build(
    assets: &Path,
    cache: &OnceLock<Loaded>,
    folder: &Path,
    place: &Place,
    id: &str,
    ticket: &Ticket,
) -> Result<Ready, Failure> {
    let cancelled = || (M6H_E_HOST, cmd_code::BY_USER.to_owned());
    let check = || if ticket.stop.is_cancelled() { Err(cancelled()) } else { Ok(()) };
    if let Place::New(fresh) = place {
        fresh.folder(RESEARCH_SUBDIR).and_then(|()| fresh.file(MARKER, id.as_bytes())).map_err(failed)?;
    }
    check()?;
    let loaded = match cache.get() {
        Some(loaded) => loaded.clone(),
        None => {
            let loaded = Loaded::load(assets).map_err(|r| (M6H_E_HOST, format!("{}: {}", r.code, r.message)))?;
            let _ = cache.set(loaded.clone());
            loaded
        }
    };
    check()?;
    let store = match place {
        Place::Old(held) => JournalStore::open(Box::new(held.clone())),
        Place::New(fresh) => JournalStore::fresh(fresh),
    }
    .map_err(|e| (M6H_E_SESSION, format!("research journal: {e:?}")))?;
    let secret = Secret::launch();
    let kernel = loaded.kernel().clone();
    let mut layer = if matches!(place, Place::Old(_)) {
        CommandLayer::open(kernel, panel::table(), secret.clone(), store)
            .map_err(|e| (M6H_E_SESSION, format!("research reopen: {e:?}")))?
    } else {
        let solved = kernel.solved();
        let none = kernel.protected_set(&[]).map_err(|e| (M6H_E_SESSION, format!("{e:?}")))?;
        CommandLayer::new_with_profile(
            kernel,
            panel::table(),
            secret.clone(),
            store,
            id,
            solved,
            none,
            Profile::Research,
        )
    };
    if let Some(e) = layer.recovery() {
        return Err((M6H_E_SESSION, format!("research recovery: {e:?}")));
    }
    check()?;
    c600_tools::workspace::install(&mut layer);
    let mut host = Host::owned(loaded, Grant::new());
    host.serve(&mut layer).map_err(|e| (M6H_E_HOST, format!("{}: {}", e.code, e.detail)))?;
    host.set_stopper(ticket.stop.clone());
    host.restore(&layer, &folder.join(RESEARCH_SUBDIR));
    check()?;
    let opened = Opened {
        revision: layer.revision().clone(),
        digest: host.research(),
        restored: fp5_to_value(host.restored()),
        layer: Arc::new(Mutex::new(layer)),
        shell: Shell::new(secret.clone(), id),
    };
    Ok((opened, host, Shell::new(secret, &format!("{id}-stop"))))
}

// Windows stable Rust does not expose link count on Metadata. Keep the native
// handle inspection here at the C boundary until the platform supplies it.
#[cfg(windows)]
mod native {
    use std::{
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
        #[link(name = "kernel32")]
        extern "system" {
            fn GetFileInformationByHandle(handle: *mut std::ffi::c_void, info: *mut Information) -> i32;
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
        if info.links != 1 || info.attributes & 0x400 != 0 {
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
    pub fn check(_: &File) -> io::Result<()> {
        Ok(())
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
            let value = answer.as_ref().map(fp5_to_value);
            return Snapshot::Row { job, receipt, revision, digest: host.research(), answer, value };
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
    let digest = host.research();
    let answer = json::object([
        ("job", Value::Int(job as i64)),
        ("name", Value::String(name.clone())),
        ("state", Value::String(state.into())),
        ("sha256", hash.map_or(Value::Null, Value::String)),
        ("code", code.map_or(Value::Null, |s| Value::String(s.into()))),
        ("detail", detail),
        ("research", Value::String(digest.clone())),
    ]);
    Snapshot::Grant { job, name, digest, answer }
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
    research_digest: String,
}
impl Drop for Session {
    fn drop(&mut self) {
        for job in self.live.values() {
            job.ticket.cancel();
        }
        drop(self.to.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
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
    /// Starts to open a session. Its worker first waits for the end of `previous`, an opening that came to nothing.
    fn start(
        assets: PathBuf,
        cache: Arc<OnceLock<Loaded>>,
        folder: PathBuf,
        reopen: bool,
        previous: Option<Session>,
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
                if !ticket.start() {
                    return;
                }
                let (opened, mut host, mut control) = match open(&assets, &cache, &folder, reopen, &ticket) {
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
        };
        let live = BTreeMap::from([(base, Job { ticket: opening.clone(), row })]);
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
            research_digest: String::new(),
        })
    }

    fn enqueue(&mut self, work: Work, command: String, request: String, row: Option<String>) -> Result<u64, Failure> {
        let job = self.next;
        self.next += 1;
        let ticket = Ticket::new(job);
        self.to
            .as_ref()
            .ok_or_else(unavailable)?
            .send((ticket.clone(), work))
            .map_err(|_| (M6H_E_HOST, stopped().message))?;
        self.live.insert(
            job,
            Job { ticket, row: JobRow { owner: M6H_JOB_RESEARCH, job, command, request, row, running: false } },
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
                    match result {
                        Ok(opened) => {
                            self.published.insert(self.base);
                            self.opened = Some(opened);
                        }
                        Err(error) => self.failure = Some(error),
                    }
                }
                Ok(Snapshot::Grant { job, name, digest, answer }) => {
                    self.live.remove(&job);
                    if answer.get("state").and_then(Value::as_str) == Some("ready") {
                        self.published.insert(job);
                    }
                    self.opened.as_mut().unwrap().digest = digest;
                    if self.grants.get(&name).and_then(|v| v.get("job")).and_then(Value::as_i64) == Some(job as i64) {
                        self.grants.insert(name, answer);
                    }
                }
                Ok(Snapshot::Row { job, mut receipt, revision, digest, answer, value }) => {
                    let open = self.opened.as_mut().unwrap();
                    open.revision = revision;
                    open.digest = digest;
                    let row = self.live.remove(&job).unwrap().row;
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
                            self.answers.insert(job, answer);
                            self.results.push_back(ResultRow {
                                owner: M6H_JOB_RESEARCH,
                                job,
                                command: receipt.command.clone(),
                                request: receipt.request.clone(),
                                row: Some(name),
                                kind: "program_value",
                                digest: result.digest.clone(),
                                state,
                                revision: Some(completion.revision.clone()),
                                value,
                            });
                            self.evict();
                        }
                    }
                    self.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) if self.failure.is_some() || self.opening.phase() == CANCELLED => break,
                Err(TryRecvError::Disconnected) => return Err(stopped()),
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
        } else {
            Err(Refusal::new(JOB_NOT_LIVE, format!("the research job {id} is not live")))
        }
    }

    /// Whether this opening came to nothing: it failed, or it was cancelled in time.
    fn ended(&mut self) -> bool {
        let stopped = self.pump().is_err();
        self.opened.is_none() && (stopped || self.failure.is_some() || self.opening.phase() == CANCELLED)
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
                    } else if answer_empty(value.get("answer")) {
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

#[derive(Default)]
pub struct Research {
    session: Option<Session>,
    cache: Arc<OnceLock<Loaded>>,
}

impl Research {
    fn session_mut(&mut self) -> Result<&mut Session, Failure> {
        let session = self.session.as_mut().ok_or_else(unavailable)?;
        session.pump().map_err(|e| (M6H_E_HOST, e.message))?;
        if session.opened.is_none() {
            return Err(unavailable());
        }
        Ok(session)
    }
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

fn answer_empty(answer: Option<&Fp5>) -> bool {
    match answer {
        None | Some(Fp5::Null) => true,
        Some(Fp5::List(items)) => items.is_empty(),
        Some(Fp5::Object(fields)) => {
            let mut lists = fields.values().filter_map(|value| match value {
                Fp5::List(items) => Some(items),
                _ => None,
            });
            let first = lists.next();
            first.is_some_and(|items| items.is_empty()) && lists.all(|items| items.is_empty())
        }
        Some(_) => false,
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

/// Checks that `row` is one of the eleven built research rows; otherwise explains plainly why it is refused.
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
            let previous = shell.research.session.take();
            let session = Session::start(shell.assets.clone(), shell.research.cache.clone(), folder, reopen, previous)?;
            shell.answer = json::object([
                ("version", Value::Int(RESULTS_VERSION)),
                ("job", Value::Int(session.base as i64)),
                ("state", Value::String("loading".into())),
            ])
            .canonical();
            shell.research.session = Some(session);
            Ok(())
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
            let session = shell.research.session.take().ok_or_else(unavailable)?;
            drop(session);
            shell.answer =
                json::object([("version", Value::Int(RESULTS_VERSION)), ("open", Value::Bool(false))]).canonical();
            Ok(())
        })
    }
}

/// Grants the file at `path` (UTF-8) for reading under the logical archive name `name` (UTF-8) in the research
/// session's own file grant. Returns {version, name, job, research, state: loading}.
/// Poll status.grants[name]: `sha256` is the file that the name stands for, beside `state` ready, error or cancelled. A
/// replacement that failed or was cancelled keeps the earlier file, so its digest stands beside the error's code, and
/// `detail` says why it failed; null says that the name holds no file.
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
            let name = utf8(name, name_len, "grant name")?;
            let path = Path::new(utf8(path, path_len, "grant path")?);
            let session = shell.research.session_mut()?;
            let path = std::path::absolute(path).map_err(|e| (M6H_E_INVALID_ARGUMENT, e.to_string()))?;
            shell.answer = session.grant(name, Work::Read(name.to_owned(), path))?.canonical();
            Ok(())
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
            let name = utf8(name, name_len, "grant name")?;
            let path = Path::new(utf8(path, path_len, "grant path")?);
            let session = shell.research.session_mut()?;
            let grant = Grant::new()
                .write_checked(name, path, native::check, native::guard)
                .map_err(|e| (M6H_E_HOST, format!("{}: {e}", cmd_code::NOT_GRANTED)))?;
            shell.answer = session.grant(name, Work::Write(name.to_owned(), grant))?.canonical();
            Ok(())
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

/// Invokes one of the eleven built research rows (`row`, UTF-8) with JSON object arguments `args` (UTF-8; null/empty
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
            let row = utf8(row, row_len, "research row")?;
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
            }
            session.receipts.insert((receipt.command.clone(), receipt.request.clone()), receipt.clone());
            shell.answer = receipt.to_json().canonical();
            Ok(())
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
            shell.answer = read_json(&read, &receipt, session).canonical();
            Ok(())
        })
    }
}

/// Reads the research session's current state without blocking: whether it is open, its profile, revision, research
/// data digest, reopen restoration summary, live job count, and the last valid result recorded per row.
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
            let (state, code, message) = match session {
                None => ("closed", Value::Null, Value::Null),
                Some(s) if s.opening.phase() == CANCELLED => {
                    // Only what could not be taken back is worth a word.
                    let stays = s.failure.as_ref().map(|(_, why)| why).filter(|why| *why != cmd_code::BY_USER);
                    let stays = stays.map_or(Value::Null, |why| Value::String(why.clone()));
                    ("cancelled", Value::String(cmd_code::BY_USER.into()), stays)
                }
                Some(s) if s.failure.is_some() => {
                    let (_, message) = s.failure.as_ref().unwrap();
                    let code =
                        if message.starts_with(GRANT_MISMATCH) { GRANT_MISMATCH } else { "m6h:research.open_failed" };
                    ("error", Value::String(code.into()), Value::String(message.clone()))
                }
                Some(_) if open.is_some() => ("open", Value::Null, Value::Null),
                Some(_) => ("loading", Value::Null, Value::Null),
            };
            shell.answer = json::object([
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
            ])
            .canonical();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_session::disk::FsDisk;
    use c600_session::fresh::{self, Step, UNFINISHED};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("c600-research-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// NEW-2: a new session that does not come to its end leaves the folder, and the missing folders above it, as they
    /// were.
    #[test]
    fn a_new_session_that_is_not_written_whole_leaves_nothing() {
        let dir = scratch("new");
        let empty = dir.join("empty");
        std::fs::create_dir(&empty).unwrap();
        let open = |folder: &Path| {
            let fresh = Fresh::start(folder, outside_sessions)?;
            fresh.folder(RESEARCH_SUBDIR)?;
            fresh.file(MARKER, b"id")?;
            let store = JournalStore::fresh(&fresh).map_err(|e| io::Error::other(e.detail))?;
            io::Result::Ok((fresh, store))
        };
        for folder in [empty.clone(), dir.join("missing/deeper")] {
            // One that is cancelled.
            drop(open(&folder).unwrap());
            assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
            assert!(!dir.join("missing").exists());

            let (fresh, _store) = open(&folder).unwrap();
            let mut disk = fresh.disk();
            disk.append(JOURNAL, b"first").unwrap();
            disk.create("objects/aa", b"state").unwrap();
            // Its folder does not exist.
            assert!(disk.create("a/b", b"").is_err());
            assert!(fresh.finish().is_err());
            assert!(disk.append(JOURNAL, b"more").is_err(), "a failed session takes no write");
            assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
            assert!(!dir.join("missing").exists());

            let (fresh, _store) = open(&folder).unwrap();
            let mut disk = fresh.disk();
            disk.append(JOURNAL, b"first").unwrap();
            disk.create("objects/aa", b"state").unwrap();
            fresh.finish().unwrap();
            disk.append(JOURNAL, b" second").unwrap();
            assert_eq!(std::fs::read(folder.join(JOURNAL)).unwrap(), b"first second");
            assert_eq!(std::fs::read(folder.join("research/session")).unwrap(), b"id");
            // Another opening finds it there and takes nothing of it away.
            assert!(open(&folder).is_err());
            assert_eq!(std::fs::read(folder.join("research/session")).unwrap(), b"id");
            drop((disk, _store));
            for file in ["journal", "lock", "objects/aa", "research/session"] {
                std::fs::remove_file(folder.join(file)).unwrap();
            }
            for part in ["objects", "research"] {
                std::fs::remove_dir(folder.join(part)).unwrap();
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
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

        let mut session = Session::start(PathBuf::new(), Arc::default(), dir.join("none"), true, None).unwrap();
        let ticket = Ticket::new(7);
        let row = JobRow {
            owner: M6H_JOB_RESEARCH,
            job: 7,
            command: String::new(),
            request: String::new(),
            row: None,
            running: true,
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

    /// P8-17: of two openers of one new folder the first gets it. The second, which comes while the first is building,
    /// is refused and takes nothing of it away; the first session is whole and reopens.
    #[test]
    fn one_of_two_openers_gets_a_new_folder() {
        let dir = scratch("two");
        let folder = dir.join("above/session");
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap().join("assets");
        let cache = OnceLock::new();
        let open = |reopen: bool| {
            let ticket = Ticket::new(1);
            assert!(ticket.start());
            load(&assets, &cache, &folder, reopen, &ticket)
        };
        let (ready, place) = open(false).unwrap();
        for reopen in [false, true] {
            let Err((_, why)) = open(reopen) else { panic!("reopen {reopen}") };
            assert!(why.contains("was not finished") && why.contains("session"), "{why}");
        }
        place.commit(&folder).unwrap();
        drop(ready);
        assert!(open(false).is_err());
        drop(open(true).unwrap());

        // Two that come at the same moment.
        for round in 0..20 {
            let folder = dir.join(format!("race-{round}"));
            let gate = std::sync::Barrier::new(2);
            let one = || {
                gate.wait();
                let place = Fresh::start(&folder, outside_sessions);
                gate.wait();
                place.is_ok()
            };
            let won = std::thread::scope(|scope| {
                let (a, b) = (scope.spawn(one), scope.spawn(one));
                (a.join().unwrap(), b.join().unwrap())
            });
            assert!(won.0 != won.1, "{won:?}");
            // At most the empty folder stays, when one of them made it and the other took it.
            let left = std::fs::read_dir(&folder).map_or(0, |entries| entries.count());
            assert_eq!(left, 0, "both gave back what they made");
            drop(Fresh::start(&folder, outside_sessions).expect("the place is free again"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P8-21: the marker is written like everything else in the folder, durably and before the journal.
    #[test]
    fn a_new_sessions_marker_is_durable_before_its_journal() {
        let dir = scratch("marker");
        let folder = dir.join("session");
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = seen.clone();
        fresh::watch(Some(Box::new(move |step, at| {
            log.borrow_mut().push((step, at.to_owned()));
            Ok(())
        })));
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap().join("assets");
        let ticket = Ticket::new(1);
        let (ready, place) = load(&assets, &OnceLock::new(), &folder, false, &ticket).unwrap();
        place.commit(&folder).unwrap();
        fresh::watch(None);
        drop(ready);
        let seen = seen.borrow();
        let at = |step, name: &str| {
            let at = seen.iter().position(|one| *one == (step, folder.join(name)));
            at.unwrap_or_else(|| panic!("{step:?} {name}: {seen:?}"))
        };
        let marker = [at(Step::Sync, MARKER), at(Step::Barrier, "research")];
        assert!(marker[0] < marker[1] && marker[1] < at(Step::File, JOURNAL));
        assert!(at(Step::Sync, JOURNAL) < at(Step::Remove, UNFINISHED));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Everything below `dir`, by its path from there; a folder has no bytes.
    fn tree(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut open = vec![dir.to_owned()];
        while let Some(at) = open.pop() {
            for entry in std::fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(dir).unwrap().to_str().unwrap().replace('\\', "/");
                found.insert(name, path.is_file().then(|| std::fs::read(&path).unwrap()));
                if path.is_dir() {
                    open.push(path);
                }
            }
        }
        found
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum End {
        Failure,
        Cancel,
        Crash,
    }

    /// Rules 3 and 4 on the session of research: a failure and a cancel at every step take back what was made and keep
    /// another program's file; after a crash at any step nobody opens the folder.
    #[test]
    fn a_new_session_that_ends_at_any_step_is_taken_back_or_refused() {
        let dir = scratch("steps");
        let folder = dir.join("above/session");
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap().join("assets");
        let cache = OnceLock::new();
        let try_open = |folder: &Path, reopen: bool| {
            let ticket = Ticket::new(1);
            assert!(ticket.start());
            open(&assets, &cache, folder, reopen, &ticket).map(drop).map_err(|(_, why)| why)
        };
        for end in [End::Failure, End::Cancel, End::Crash] {
            let mut ended = 0;
            for n in 1.. {
                let ticket = Ticket::new(1);
                assert!(ticket.start());
                let count = std::rc::Rc::new(std::cell::Cell::new(0));
                let (seen, place, stop) = (count.clone(), folder.clone(), ticket.clone());
                fresh::watch(Some(Box::new(move |step, _| {
                    if step != Step::Undo {
                        seen.set(seen.get() + 1);
                    }
                    if step != Step::Undo && seen.get() == n && end != End::Crash && place.is_dir() {
                        std::fs::write(place.join("note.txt"), b"note").unwrap();
                    }
                    match end {
                        End::Cancel if seen.get() == n => drop(stop.cancel()),
                        End::Failure if seen.get() == n && step != Step::Undo => {
                            return Err(io::Error::other("injected"))
                        }
                        End::Crash if seen.get() >= n => return Err(io::Error::other("injected")),
                        _ => {}
                    }
                    Ok(())
                })));
                let made = open(&assets, &cache, &folder, false, &ticket).map(drop).map_err(|(_, why)| why);
                fresh::watch(None);
                if count.get() < n {
                    made.unwrap();
                    break;
                }
                let left = tree(&dir);
                if left.contains_key("above/session/journal") && !left.contains_key("above/session/unfinished") {
                    // The session existed before the end came.
                    assert_eq!(made.is_ok(), end == End::Cancel);
                    assert!(made.err().is_none_or(|why| why.contains("was made")));
                    assert_eq!(try_open(&folder, true), Ok(()));
                } else if end == End::Crash && left.contains_key("above/session/unfinished") {
                    ended += 1;
                    for place in [folder.clone(), folder.join("inside/deeper")] {
                        for reopen in [false, true] {
                            let why = try_open(&place, reopen).unwrap_err();
                            assert!(why.contains("was not finished") && why.contains("session`"), "{n}: {why}");
                        }
                        let why = Fresh::start(&place, outside_research).map(drop).unwrap_err().to_string();
                        assert!(why.contains("was not finished"), "{n}: {why}");
                    }
                    assert!(Grant::new()
                        .read_checked("a", &folder.join("unfinished"), &Cancel::new(), |_| Ok(()))
                        .is_err());
                    assert!(tree(&dir) == left, "{n}: a refusal wrote something");
                } else {
                    ended += 1;
                    let why = made.unwrap_err();
                    // Another's file that comes before the first look ends the attempt by itself.
                    let word = if end == End::Cancel { cmd_code::BY_USER } else { "injected" };
                    assert!(why.contains(word) || end == End::Cancel && why.contains("is not empty"), "{n}: {why}");
                    let noted = left.contains_key("above/session/note.txt");
                    assert_eq!(left.values().flatten().count(), usize::from(noted), "{end:?} {n}: {left:?}");
                    assert_eq!(why.contains("not taken back"), noted || !left.is_empty(), "{end:?} {n}: {why}");
                    // Of the folders those stay that hold the note, or that a crash left empty.
                    let folders = ["above", "above/session", "above/session/note.txt"];
                    assert!(left.keys().all(|name| folders.contains(&name.as_str())), "{end:?} {n}: {left:?}");
                    assert!(end == End::Crash || noted || left.is_empty(), "{end:?} {n}: {left:?}");
                }
                let _ = std::fs::remove_dir_all(dir.join("above"));
            }
            assert!(ended > 20, "{end:?} {ended}");
            let _ = std::fs::remove_dir_all(dir.join("above"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
