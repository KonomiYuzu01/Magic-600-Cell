//! The files below the store: a directory on a real file system, or memory that fails, tears and crashes on request.
//!
//! A store keeps two kinds of file, named with `/` separators: the journal `journal` and the content-addressed
//! objects `objects/<sha256>` (state objects, and the command store's record objects). Nothing written is durable until
//! [`Disk::sync`] returns for that file.
//!
//! A store takes the session lock ([`Disk::lock`]) before it reads the journal, so one process opens a session at
//! a time (KN4.1). Every disk takes it: [`FsDisk`] locks the file [`LOCK`] in its directory, and `MemDisk`, the memory
//! disk that only tests use (the `mem-disk` feature), holds a lock among its clones (finding E2 of the KN5 boundary
//! attack; the owner's reading of 18 November 2026, `docs/wiki/decisions/owner-decisions-2026-11-18.md`).

#[cfg(feature = "mem-disk")]
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
#[cfg(feature = "mem-disk")]
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

pub use crate::place::Mark;
use crate::place::{self, Input};
use crate::store::JOURNAL;

/// The operations a store needs. Every call but [`Disk::read`], [`Disk::read_start`] and [`Disk::lock`] is a write and
/// counts toward the write index of a `MemDisk`.
pub trait Disk: Send {
    /// A cheap read handle for a settled prefix. Cloning it neither takes another
    /// session lock nor reads any bytes. Unsupported disks fail closed.
    fn backup_files(&self) -> Option<BackupFiles> {
        None
    }
    /// The whole file, or `None` if it does not exist.
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>>;
    /// The first `limit` bytes of the file, or all of a shorter one, or `None` if it does not exist. This default reads
    /// the whole file. A disk over real files reads no more than the limit, and a disk over another disk passes the
    /// call on.
    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        let mut bytes = self.read(name)?;
        bytes.iter_mut().for_each(|bytes| bytes.truncate(limit));
        Ok(bytes)
    }
    /// Appends bytes at the end of the file, creating it if needed.
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()>;
    /// Writes the file whole, replacing any earlier contents. A disk over real files keeps those until the new ones are
    /// whole.
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()>;
    /// Cuts the file to `len` bytes.
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()>;
    /// Makes the file's current contents and its name durable.
    fn sync(&mut self, name: &str) -> io::Result<()>;
    /// What tells the file from every later state of it without reading it, or `None` where the disk cannot tell. Only for a
    /// session whose lock the disk holds: one that lost it answers `io::ErrorKind::WouldBlock`. This default cannot tell.
    fn mark(&mut self, _name: &str) -> io::Result<Option<Mark>> {
        Ok(None)
    }
    /// Takes the session lock, which the disk holds until it is dropped: one process opens a session at a time
    /// (KN4.1). A lock that another opener holds is refused with `io::ErrorKind::WouldBlock`. Every disk implements
    /// it; there is no default that takes no lock (finding E2).
    fn lock(&mut self) -> io::Result<()>;
}

/// [`Disk::read_start`] of the file at `path`.
pub(crate) fn file_start(path: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(limit as u64).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// The name of a directory's lock file, which [`FsDisk`] creates empty and never removes.
pub const LOCK: &str = "lock";

/// A directory on the file system. [`Disk::sync`] makes a file's contents durable and then its directory entry, through
/// the platform layer's directory barrier (`c600_platform::sync_directory`) on every platform: on Windows a flush of a
/// directory handle opened for adding entries (LP6-05, closing the M6 gap that `rust/README.md` recorded). The
/// folders that [`FsDisk::new`] creates have their own entries made durable in their parents.
///
/// Its session lock is an exclusive lock on the file [`LOCK`], taken with std's `File::try_lock` (`LockFileEx` on
/// Windows, `flock` on Unix). Its open handle holds the lock until the disk is dropped, and the operating system
/// releases it when the process ends, a hard exit included. A second handle conflicts even in the same process,
/// so a second `FsDisk` on the same directory is refused too. Before the lock is decided, [`FsDisk::new`] creates
/// the directory and its `objects` folder, only if it is missing, and [`Disk::lock`] creates the empty lock file,
/// only if it is missing and the directory holds no journal (below); a refused disk reads and writes no journal and
/// no state object. [`FsDisk::existing`], for a session that is there, creates none of them, nor a journal.
///
/// A lock on a file holds only while the file keeps its name (finding E1 of the KN5 boundary attack). On Windows the
/// lock file is opened through the platform layer (`c600_platform::open_lock_file`, RPI.52) with a handle that
/// denies delete sharing, so while the session is held nothing can delete or rename the file, and a removal of the
/// whole session directory fails too (elsewhere it succeeds). Outside Windows the file can be removed while it is
/// held, and when nobody holds the session it can be removed everywhere. Two rules cover a removal on every platform:
/// [`Disk::lock`] creates the lock file only in a directory that holds no journal, since a store takes the lock before
/// it writes the journal and `FsDisk` never removes the lock file, so a journal without a lock file means that
/// something outside the store removed it, and the opener is refused as a held session is
/// (`io::ErrorKind::WouldBlock`), changing no file; and a disk that holds the lock puts back an empty lock file, if one
/// is missing, when it is dropped, so the session opens again once its holder is gone. Outside Windows a lock file
/// removed and then created again by something outside the store while the session is held lets a second opener in.
///
/// A hard exit alone leaves the lock file in place: the store never removes it. When something outside the store (a
/// person, a sync service, an antivirus) removed it while no opener held the session, or, outside Windows, while a
/// holder held it that then ended without dropping its disk, the session is refused until an empty `lock` file is
/// restored, by hand or through [`FsDisk::open_anyway`], the engine's explicit "open anyway" (the owner's reading, 18
/// November 2026). It sees only this machine's lock: a session in a folder that another machine or a sync service
/// shares can be held elsewhere, and the open anyway does not see it.
pub struct FsDisk {
    root: PathBuf,
    lock: Option<Held>,
    missing: Missing,
    /// Whether an open file has one name only, asked of a file beside the journal before each append.
    single: fn(&fs::File) -> io::Result<()>,
}

/// What a missing name is to an [`FsDisk`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// It is made, except a lock file next to a journal.
    Made,
    /// It is made, a lock file next to a journal included.
    PutBack,
    /// The session exists, so neither its lock file nor its journal is ever made.
    Refused,
}

impl FsDisk {
    /// A store in `root`, which is created if missing.
    pub fn new(root: &Path) -> io::Result<FsDisk> {
        FsDisk::with(root, Missing::Made)
    }

    /// The engine's explicit "open anyway" for a session whose lock file is missing next to its journal: an
    /// [`FsDisk::new`] whose [`Disk::lock`] puts back the empty lock file and takes it, where a plain disk refuses.
    /// While this machine's lock is held it refuses as any opener is (`io::ErrorKind::WouldBlock`): the lock file is
    /// there, and on Windows it cannot be removed while it is held. It sees no lock that another machine or a sync
    /// service holds on a shared folder, and outside Windows no holder of a lock file that was removed. It has no UI
    /// (the owner's reading of finding E1, 18 November 2026).
    pub fn open_anyway(root: &Path) -> io::Result<FsDisk> {
        FsDisk::with(root, Missing::PutBack)
    }

    /// The store of the session that is in `root`: neither this nor its [`Disk::lock`] creates anything, and its
    /// [`Disk::append`] never makes a journal. A missing lock file next to a journal is refused as [`FsDisk::new`]'s is.
    pub fn existing(root: &Path) -> FsDisk {
        FsDisk::existing_with(root, crate::fresh::one_name)
    }

    /// [`FsDisk::existing`] with the host's own look at the names of a file.
    pub(crate) fn existing_with(root: &Path, single: fn(&fs::File) -> io::Result<()>) -> FsDisk {
        let _ = place::started();
        FsDisk { root: root.to_path_buf(), lock: None, missing: Missing::Refused, single }
    }

    /// Lets the lock go and leaves the folder as it is.
    pub(crate) fn release(mut self) {
        self.lock = None;
    }

    fn with(root: &Path, missing: Missing) -> io::Result<FsDisk> {
        let _ = place::started();
        let objects = root.join("objects");
        // The folders this call creates, outermost first, so that each new entry is made durable in its parent: a
        // fresh destination's first publication then names its objects in folders that themselves survive (LP6-05).
        let created: Vec<PathBuf> = objects
            .ancestors()
            .filter(|folder| !folder.as_os_str().is_empty())
            .take_while(|folder| !folder.exists())
            .map(Path::to_path_buf)
            .collect();
        fs::create_dir_all(&objects)?;
        for folder in created.iter().rev() {
            let parent = folder.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
            c600_platform::sync_directory(parent)?;
        }
        Ok(FsDisk { root: root.to_path_buf(), lock: None, missing, single: crate::fresh::one_name })
    }

    fn path(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.root.clone(), |path, part| path.join(part))
    }
}

impl Disk for FsDisk {
    fn backup_files(&self) -> Option<BackupFiles> {
        Some(BackupFiles(Backing::Folder(self.root.clone(), self.single)))
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn read_start(&mut self, name: &str, limit: usize) -> io::Result<Option<Vec<u8>>> {
        file_start(&self.path(name), limit)
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self.path(name);
        let create = name != JOURNAL || self.missing != Missing::Refused;
        // The journal was looked at when the session was opened. Another file is written in place too, so it is written
        // only while this folder alone has it.
        if name != JOURNAL && path.symlink_metadata().is_ok_and(|entry| !entry.is_file()) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "not a file of this folder"));
        }
        let mut file = OpenOptions::new().create(create).append(true).open(path)?;
        if name != JOURNAL {
            (self.single)(&file)?;
        }
        file.write_all(bytes)
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self.path(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&path).is_ok_and(|earlier| earlier == bytes) {
                    return Ok(());
                }
                // The file that is there may have other names, so it is never written in place, and a stop may come at any
                // moment, so it stands until the new one is whole beside it.
                place::whole(path.parent().unwrap_or(&self.root), bytes, |new| {
                    fs::rename(new, &path)?;
                    place::durable_step("replaced", &path);
                    Ok(())
                })
            }
            made => made?.write_all(bytes),
        }
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        OpenOptions::new().write(true).open(self.path(name))?.set_len(len)
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        let path = self.path(name);
        OpenOptions::new().write(true).open(&path)?.sync_all()?;
        match path.parent() {
            Some(parent) if parent.as_os_str().is_empty() => c600_platform::sync_directory(Path::new(".")),
            Some(parent) => c600_platform::sync_directory(parent),
            None => Ok(()),
        }
    }

    fn mark(&mut self, name: &str) -> io::Result<Option<Mark>> {
        let Some(Held(held)) = &self.lock else { return Ok(None) };
        Mark::of(&self.path(name), held, &self.path(LOCK))
    }

    fn lock(&mut self) -> io::Result<()> {
        if self.lock.is_some() {
            return Ok(());
        }
        let path = self.path(LOCK);
        let file = match c600_platform::open_lock_file(&path, false) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if self.missing != Missing::PutBack && self.path(JOURNAL).try_exists()? {
                    let detail = concat!(
                        "the session has a journal and no lock file: something removed the lock file, and another ",
                        "opener may hold the session; if none does, the open anyway puts the lock file back",
                    );
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, detail));
                }
                if self.missing == Missing::Refused {
                    return Err(e);
                }
                c600_platform::open_lock_file(&path, true)?
            }
            Err(e) => return Err(e),
        };
        match file.try_lock() {
            Ok(()) => {
                self.lock = Some(Held(file));
                Ok(())
            }
            Err(fs::TryLockError::WouldBlock) => {
                Err(io::Error::new(io::ErrorKind::WouldBlock, "another opener holds the session lock"))
            }
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

/// The handle that holds the session lock. It unlocks before it closes: a child process that is just starting holds a
/// copy of the handle for a moment, and closing this one alone would leave the lock with the copy.
struct Held(fs::File);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Drop for FsDisk {
    /// Puts back an empty lock file that something outside the store removed while this disk held the session, so
    /// that the session opens again once the holder is gone. A disk that holds no lock leaves the directory as it is.
    fn drop(&mut self) {
        // The held handle is closed first, so that a name it still occupies is free.
        if self.lock.take().is_some() {
            let _ = OpenOptions::new().write(true).create_new(true).open(self.path(LOCK));
        }
    }
}

/// How an injected failure behaves.
#[cfg(feature = "mem-disk")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The write does nothing and reports an error.
    Error,
    /// An append writes only its first `n` bytes, then reports an error.
    Partial(usize),
    /// The write takes effect, a sync even durably, and still reports an error.
    Persisted,
}

#[cfg(feature = "mem-disk")]
#[derive(Clone, Default)]
struct MemFile {
    current: Option<Vec<u8>>,
    durable: Option<Vec<u8>>,
}

#[cfg(feature = "mem-disk")]
#[derive(Default)]
struct MemState {
    files: BTreeMap<String, MemFile>,
    writes: u64,
    reads: u64,
    faults: BTreeMap<u64, Fault>,
    fail_from: Option<u64>,
    hold_at: Option<u64>,
    held: bool,
    /// The ticket of the clone that holds the session lock, if one does.
    locked_by: Option<u64>,
    /// The last ticket issued.
    tickets: u64,
}

/// A disk in memory, shared by its clones, for tests only (the `mem-disk` feature): a test keeps one clone to inject
/// failures, crash and inspect, and hands another to the store. Writes are numbered from 0 in the order they are
/// attempted.
///
/// Its session lock is held by one clone among all the clones of a disk, from its [`Disk::lock`] until that clone is
/// dropped or the disk crashes ([`MemDisk::crash`]: the process that held it is gone), so a second store on a disk
/// that a first store holds is refused (`io::ErrorKind::WouldBlock`), as on a file system (finding E2). A new clone
/// holds no lock.
#[cfg(feature = "mem-disk")]
#[derive(Default)]
pub struct MemDisk {
    shared: Arc<(Mutex<MemState>, Condvar)>,
    /// The ticket this clone took the session lock with.
    ticket: Option<u64>,
}

#[cfg(feature = "mem-disk")]
impl Clone for MemDisk {
    fn clone(&self) -> MemDisk {
        MemDisk { shared: Arc::clone(&self.shared), ticket: None }
    }
}

#[cfg(feature = "mem-disk")]
impl Drop for MemDisk {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket.take() {
            let mut s = self.state();
            if s.locked_by == Some(ticket) {
                s.locked_by = None;
            }
        }
    }
}

#[cfg(feature = "mem-disk")]
impl MemDisk {
    pub fn new() -> MemDisk {
        MemDisk::default()
    }

    fn state(&self) -> MutexGuard<'_, MemState> {
        self.shared.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The number of writes attempted so far, which is the index of the next one.
    pub fn writes(&self) -> u64 {
        self.state().writes
    }

    /// The number of reads so far.
    pub fn reads(&self) -> u64 {
        self.state().reads
    }

    /// Makes the write with this index fail.
    pub fn fail_write(&self, index: u64, fault: Fault) {
        self.state().faults.insert(index, fault);
    }

    /// Makes every write from this index on fail with [`Fault::Error`].
    pub fn fail_from(&self, index: u64) {
        self.state().fail_from = Some(index);
    }

    /// Removes every scheduled failure.
    pub fn heal(&self) {
        let mut s = self.state();
        s.faults.clear();
        s.fail_from = None;
    }

    /// Power loss: every file keeps only what was synced.
    pub fn crash(&self) {
        self.crash_keeping("", 0);
    }

    /// Power loss in which the unsynced appended tail of `name` partly reached the disk: it keeps up to `extra` bytes
    /// past its durable length, a torn append.
    pub fn crash_keeping(&self, name: &str, extra: usize) {
        let mut s = self.state();
        for (file_name, file) in s.files.iter_mut() {
            let mut kept = file.durable.clone();
            if file_name == name {
                if let (Some(durable), Some(current)) = (&file.durable, &file.current) {
                    if current.len() > durable.len() && current.starts_with(durable) {
                        kept = Some(current[..durable.len() + extra.min(current.len() - durable.len())].to_vec());
                    }
                }
            }
            file.current = kept.clone();
            file.durable = kept;
        }
        s.faults.clear();
        s.fail_from = None;
        s.hold_at = None;
        // The process that held the session lock is gone, and the lock with it.
        s.locked_by = None;
    }

    /// The process that holds the session lock ends without a crash: the lock is released, and every file keeps what
    /// was written, synced or not. A test calls it before it opens again a session whose first store it still owns,
    /// as a restart; the first store must not be used after it.
    pub fn end_holder(&self) {
        self.state().locked_by = None;
    }

    /// The durable bytes of a file.
    pub fn durable(&self, name: &str) -> Option<Vec<u8>> {
        self.state().files.get(name).and_then(|f| f.durable.clone())
    }

    /// Replaces the durable and current bytes of a file, as damage from outside the store would.
    pub fn overwrite(&self, name: &str, bytes: &[u8]) {
        let mut s = self.state();
        let file = s.files.entry(name.to_string()).or_default();
        file.current = Some(bytes.to_vec());
        file.durable = Some(bytes.to_vec());
    }

    /// Makes the write with this index wait, once it is reached, until [`MemDisk::release`].
    pub fn hold_write(&self, index: u64) {
        self.state().hold_at = Some(index);
    }

    /// Waits until a held write is waiting.
    pub fn wait_held(&self) {
        let (lock, cvar) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !s.held {
            s = cvar.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Lets a held write go on.
    pub fn release(&self) {
        let (lock, cvar) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        s.hold_at = None;
        s.held = false;
        cvar.notify_all();
    }

    /// Numbers a write, honours a hold, and returns the fault scheduled for it.
    fn begin_write(&self) -> (MutexGuard<'_, MemState>, Option<Fault>) {
        let (lock, cvar) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        let index = s.writes;
        s.writes += 1;
        if s.hold_at == Some(index) {
            s.held = true;
            cvar.notify_all();
            while s.hold_at == Some(index) {
                s = cvar.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        }
        let fault = s.faults.remove(&index).or(match s.fail_from {
            Some(from) if index >= from => Some(Fault::Error),
            _ => None,
        });
        (s, fault)
    }
}

#[cfg(feature = "mem-disk")]
fn injected() -> io::Error {
    io::Error::other("injected write failure")
}

#[cfg(feature = "mem-disk")]
impl Disk for MemDisk {
    fn backup_files(&self) -> Option<BackupFiles> {
        Some(BackupFiles(Backing::Memory(self.clone())))
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut s = self.state();
        s.reads += 1;
        Ok(s.files.get(name).and_then(|f| f.current.clone()))
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let (mut s, fault) = self.begin_write();
        let file = s.files.entry(name.to_string()).or_default();
        let current = file.current.get_or_insert_with(Vec::new);
        match fault {
            None => {
                current.extend_from_slice(bytes);
                Ok(())
            }
            Some(Fault::Error) => Err(injected()),
            Some(Fault::Partial(n)) => {
                current.extend_from_slice(&bytes[..n.min(bytes.len())]);
                Err(injected())
            }
            Some(Fault::Persisted) => {
                current.extend_from_slice(bytes);
                Err(injected())
            }
        }
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let (mut s, fault) = self.begin_write();
        let file = s.files.entry(name.to_string()).or_default();
        match fault {
            None => {
                file.current = Some(bytes.to_vec());
                Ok(())
            }
            Some(Fault::Error) => Err(injected()),
            Some(Fault::Partial(n)) => {
                file.current = Some(bytes[..n.min(bytes.len())].to_vec());
                Err(injected())
            }
            Some(Fault::Persisted) => {
                file.current = Some(bytes.to_vec());
                Err(injected())
            }
        }
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        let (mut s, fault) = self.begin_write();
        if fault == Some(Fault::Error) || matches!(fault, Some(Fault::Partial(_))) {
            return Err(injected());
        }
        let file = s.files.get_mut(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if let Some(current) = &mut file.current {
            current.truncate(len as usize);
        }
        if fault.is_some() {
            return Err(injected());
        }
        Ok(())
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        let (mut s, fault) = self.begin_write();
        if fault == Some(Fault::Error) || matches!(fault, Some(Fault::Partial(_))) {
            return Err(injected());
        }
        let file = s.files.get_mut(name).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        file.durable = file.current.clone();
        if fault.is_some() {
            return Err(injected());
        }
        Ok(())
    }

    fn lock(&mut self) -> io::Result<()> {
        let mut s = self.state();
        if self.ticket.is_some() && s.locked_by == self.ticket {
            return Ok(());
        }
        if s.locked_by.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "another store holds the memory disk's session lock",
            ));
        }
        s.tickets += 1;
        let ticket = s.tickets;
        s.locked_by = Some(ticket);
        drop(s);
        self.ticket = Some(ticket);
        Ok(())
    }
}

#[cfg(feature = "mem-disk")]
impl Input for MemoryInput {}

/// Read-only capability issued by the locked store. No archive-supplied path crosses it.
#[derive(Clone)]
pub struct BackupFiles(Backing);
#[derive(Clone)]
enum Backing {
    Folder(PathBuf, place::Single),
    #[cfg(feature = "mem-disk")]
    Memory(MemDisk),
}
impl BackupFiles {
    pub(crate) fn root(&self) -> Option<&Path> {
        match &self.0 {
            Backing::Folder(root, _) => Some(root),
            #[cfg(feature = "mem-disk")]
            Backing::Memory(_) => None,
        }
    }
    pub(crate) fn open(&self, name: &str, guard: place::Single) -> io::Result<Box<dyn Input>> {
        match &self.0 {
            Backing::Folder(root, single) => {
                let path = name.split('/').fold(root.clone(), |p, s| p.join(s));
                let f = place::open(&path, *single)?;
                guard(&f)?;
                Ok(Box::new(f))
            }
            #[cfg(feature = "mem-disk")]
            Backing::Memory(mem) => {
                let len =
                    mem.state().files.get(name).and_then(|f| f.current.as_ref()).ok_or(io::ErrorKind::NotFound)?.len()
                        as u64;
                Ok(Box::new(MemoryInput { mem: mem.clone(), name: name.into(), pos: 0, len }))
            }
        }
    }
    pub(crate) fn names(&self, sub: &str) -> io::Result<Vec<String>> {
        match &self.0 {
            Backing::Folder(root, _) => fs::read_dir(root.join(sub))?
                .map(|entry| {
                    entry?.file_name().into_string().map_err(|_| io::Error::other("unnamed non-Unicode session entry"))
                })
                .collect(),
            #[cfg(feature = "mem-disk")]
            Backing::Memory(mem) => {
                let prefix = if sub.is_empty() { String::new() } else { format!("{sub}/") };
                let names = mem
                    .state()
                    .files
                    .keys()
                    .filter_map(|n| n.strip_prefix(&prefix)?.split('/').next().map(str::to_owned))
                    .collect::<std::collections::BTreeSet<_>>();
                Ok(names.into_iter().collect())
            }
        }
    }
}

#[cfg(feature = "mem-disk")]
struct MemoryInput {
    mem: MemDisk,
    name: String,
    pos: u64,
    len: u64,
}
#[cfg(feature = "mem-disk")]
impl Read for MemoryInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut state = self.mem.state();
        state.reads += 1;
        let bytes = state.files.get(&self.name).and_then(|f| f.current.as_ref()).ok_or(io::ErrorKind::NotFound)?;
        let n = bytes.get(self.pos as usize..).unwrap_or_default().read(buf)?;
        self.pos += n as u64;
        Ok(n)
    }
}
#[cfg(feature = "mem-disk")]
impl io::Seek for MemoryInput {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.pos = match to {
            io::SeekFrom::Start(pos) => Some(pos),
            io::SeekFrom::Current(by) => self.pos.checked_add_signed(by),
            io::SeekFrom::End(by) => self.len.checked_add_signed(by),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child process that starts at the same moment holds a copy of the lock's handle until it runs its program. The
    /// session must be free for the next opener all the same.
    #[test]
    fn a_copy_of_the_locks_handle_holds_no_session_that_was_let_go() {
        let folder = std::env::temp_dir().join(format!("c600-lock-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        for release in [false, true] {
            let mut disk = FsDisk::new(&folder).unwrap();
            disk.lock().unwrap();
            let copy = disk.lock.as_ref().unwrap().0.try_clone().unwrap();
            assert_eq!(FsDisk::new(&folder).unwrap().lock().unwrap_err().kind(), io::ErrorKind::WouldBlock);
            if release {
                disk.release();
            } else {
                drop(disk);
            }
            FsDisk::new(&folder).unwrap().lock().unwrap();
            drop(copy);
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
