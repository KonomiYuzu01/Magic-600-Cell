//! The folder of a new session while it is built: one guard for a solve, a practice copy and a research session.
//!
//! 1. A missing folder is made; an empty one that the solver chose is kept. Then the file [`UNFINISHED`] is made with
//!    "create new": who makes it, builds. The folder must hold nothing else then.
//! 2. The lock, `objects`, the journal and every first member are each made with "create new" as well.
//! 3. Everything is synced and [`UNFINISHED`] is removed: from then on the session exists. Before it, a failure or a
//!    cancel takes back what the attempt made, newest first, with the lock held until all else is gone and
//!    [`UNFINISHED`] last. After it nothing is taken back.
//!
//! This keeps the windows of this program apart: everyone asks [`refuse_unfinished`], and of two creations in one
//! folder, or in a folder and one below it, at least one sees the other. A sync program or a person may put files into
//! the folder at any time: nothing that the attempt did not make is ever removed, cut or replaced. No promise is made
//! against a program that changes the files that the attempt made while it holds them.

use std::cell::RefCell;
use std::fmt::Display;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::disk::{Disk, FsDisk, LOCK};
use crate::store::JOURNAL;

/// The file that marks a folder in which a creation has begun and not ended.
pub const UNFINISHED: &str = "unfinished";

/// One change to the file system, for [`watch`].
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Folder,
    File,
    Write,
    Sync,
    Barrier,
    Link,
    Replace,
    Remove,
    Undo,
}

type Watch = Box<dyn FnMut(Step, &Path) -> io::Result<()>>;
thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Test hook: on this thread, `watch` sees every step just before it is taken, and can fail it.
#[doc(hidden)]
pub fn watch(watch: Option<Watch>) {
    WATCH.set(watch);
}

#[doc(hidden)]
pub fn step(step: Step, at: &Path) -> io::Result<()> {
    // The hook is away while it runs, so that it may use the file system itself.
    let Some(mut watch) = WATCH.take() else { return Ok(()) };
    let answer = watch(step, at);
    WATCH.set(Some(watch));
    answer
}

/// Makes the names in `folder` durable.
pub fn barrier(folder: &Path) -> io::Result<()> {
    step(Step::Barrier, folder)?;
    c600_platform::sync_directory(folder)
}

/// Whether something has the name `at`. One that cannot be looked at is an error.
pub fn there(at: &Path) -> io::Result<bool> {
    match at.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(false),
        Err(e) => Err(io::Error::new(e.kind(), format!("`{}` does not read: {e}", at.display()))),
    }
}

/// Whether `folder` has the mark. A folder with that name is none.
pub fn marked(folder: &Path) -> io::Result<bool> {
    let mark = folder.join(UNFINISHED);
    Ok(there(&mark)? && !mark.symlink_metadata()?.is_dir())
}

/// `folder` with its links resolved. What does not exist yet stands below its nearest existing ancestor.
pub fn resolved(folder: &Path) -> io::Result<PathBuf> {
    let folder = std::path::absolute(folder)?;
    let mut missing = Vec::new();
    let mut at = folder.as_path();
    let mut found = loop {
        match at.canonicalize() {
            Ok(found) => break found,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                missing.push(at.file_name().ok_or(ErrorKind::InvalidInput)?);
                at = at.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    };
    found.extend(missing.iter().rev());
    Ok(found)
}

/// Refuses `folder` when a creation in it, or in a folder above it, was not finished. Every creation, opening and grant
/// of a folder asks this before it does anything there. Nothing removes the mark by itself.
pub fn refuse_unfinished(folder: &Path) -> io::Result<()> {
    let folder = resolved(folder)?;
    for dir in folder.ancestors() {
        if marked(dir)? {
            let why = format!("unfinished session creation: a creation in `{}` was not finished", dir.display());
            return Err(io::Error::other(why));
        }
    }
    Ok(())
}

/// What one attempt made, oldest first. Unless it is kept, dropping it takes back exactly that.
#[derive(Debug, Default)]
pub struct Own {
    /// Each name, and whether it is a folder.
    made: Vec<(PathBuf, bool)>,
    /// What could not be taken back, and whether a file is among it.
    stays: Vec<String>,
    stuck: bool,
}

impl Own {
    /// Makes the folder `at`, which must not be there.
    pub fn folder(&mut self, at: &Path) -> io::Result<()> {
        step(Step::Folder, at)?;
        fs::create_dir(at)?;
        self.made.push((at.to_owned(), true));
        Ok(())
    }

    /// Makes `dir` and the missing folders above it, each with a durable name. One that is there, or that another
    /// attempt makes meanwhile, is not this one's.
    pub fn folders(&mut self, dir: &Path) -> io::Result<()> {
        let missing: Vec<&Path> =
            dir.ancestors().take_while(|dir| !dir.as_os_str().is_empty() && !dir.exists()).collect();
        for dir in missing.into_iter().rev() {
            match self.folder(dir) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            }
            barrier(dir.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new(".")))?;
        }
        Ok(())
    }

    /// Makes the file `at`, which must not be there, for its bytes to be appended.
    pub fn create(&mut self, at: &Path) -> io::Result<File> {
        step(Step::File, at)?;
        let file = OpenOptions::new().append(true).create_new(true).open(at)?;
        self.took(at);
        Ok(file)
    }

    /// Makes the file `at`, which must not be there, with `bytes`, and syncs it.
    pub fn file(&mut self, at: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.create(at)?;
        step(Step::Write, at)?;
        file.write_all(bytes)?;
        step(Step::Sync, at)?;
        file.sync_all()
    }

    /// The file `at` is this attempt's from now on.
    pub fn took(&mut self, at: &Path) {
        self.made.push((at.to_owned(), false));
    }

    /// `at` is not this attempt's any more: it is gone, or it was handed over.
    pub fn forget(&mut self, at: &Path) {
        self.made.retain(|(made, _)| made != at);
    }

    /// Removes the file `at`, of which the attempt has no more need. One that does not go stays on its list.
    pub fn retire(&mut self, at: &Path) {
        match step(Step::Undo, at).and_then(|()| fs::remove_file(at)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {}
            _ => self.forget(at),
        }
    }

    /// What `other` made is this attempt's from now on.
    pub fn adopt(&mut self, mut other: Own) {
        self.made.append(&mut other.made);
    }

    /// The attempt succeeded.
    pub fn keep(&mut self) {
        self.made.clear();
    }

    /// Takes everything back, and says what stays: a folder that holds something else, or what does not go.
    pub fn undo(&mut self) -> Option<String> {
        self.back(0);
        self.stuck = false;
        let stays = std::mem::take(&mut self.stays);
        (!stays.is_empty()).then(|| format!("not taken back: {}", stays.join(", ")))
    }

    /// Takes everything back: `why`, and what stays.
    pub fn fail(&mut self, why: impl Display) -> String {
        self.undo().map_or_else(|| why.to_string(), |stays| format!("{why}; {stays}"))
    }

    fn holds(&self, at: &Path) -> Option<usize> {
        self.made.iter().position(|(made, _)| made == at)
    }

    /// Takes back what was made after the first `kept` names.
    fn back(&mut self, kept: usize) {
        while self.made.len() > kept {
            let Some((at, folder)) = self.made.pop() else { return };
            let gone = if self.stuck && at.ends_with(UNFINISHED) {
                Err(io::Error::other("the mark stays with the rest"))
            } else {
                step(Step::Undo, &at).and_then(|()| if folder { fs::remove_dir(&at) } else { fs::remove_file(&at) })
            };
            match gone {
                Err(e) if e.kind() != ErrorKind::NotFound => {
                    self.stuck |= !folder;
                    self.stays.push(format!("`{}` ({e})", at.display()));
                }
                _ => {}
            }
        }
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        self.back(0);
    }
}

/// Whether a session may be in a folder, by what stands above it.
pub type Admit = fn(&Path) -> io::Result<()>;

/// A new session's folder, from its first name to the moment the session exists. Dropping it before takes it back.
pub struct Fresh {
    state: Arc<Mutex<State>>,
    admit: Admit,
}

struct State {
    folder: PathBuf,
    /// The locked disk; none once the attempt was taken back.
    disk: Option<FsDisk>,
    /// What the attempt made; none once the session exists.
    own: Option<Own>,
    journal: Option<File>,
    /// The write that failed: the store reports only that a record was not written.
    cause: Option<String>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    fn begin(&mut self) -> io::Result<()> {
        let taken = || io::Error::new(ErrorKind::AlreadyExists, "the session folder is not empty");
        let folder = &self.folder;
        let holds = |own: usize| match fs::read_dir(folder) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            entries => (entries?.count() <= own).then_some(()).ok_or_else(taken),
        };
        // Before the mark, so that a whole session is not marked, not even for a moment.
        holds(0)?;
        let own = self.own.get_or_insert_default();
        own.folders(folder)?;
        let exists = |e: io::Error| if e.kind() == ErrorKind::AlreadyExists { taken() } else { e };
        own.file(&folder.join(UNFINISHED), &[]).map_err(exists)?;
        barrier(folder)?;
        holds(1)?;
        own.file(&folder.join(LOCK), &[]).map_err(exists)?;
        let mut disk = FsDisk::at(folder);
        disk.lock()?;
        self.disk = Some(disk);
        own.folder(&folder.join("objects")).map_err(exists)?;
        barrier(folder)
    }

    fn at(&self, name: &str) -> PathBuf {
        name.split('/').fold(self.folder.clone(), |path, part| path.join(part))
    }

    fn disk(&mut self) -> io::Result<&mut FsDisk> {
        self.disk.as_mut().ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "the session was not made"))
    }

    fn own(&mut self) -> io::Result<&mut Own> {
        self.own.as_mut().ok_or_else(|| io::Error::new(ErrorKind::NotConnected, "the session is not being made"))
    }

    fn undo(&mut self) -> Option<String> {
        let mut own = self.own.take()?;
        self.journal = None;
        if let Some(lock) = own.holds(&self.folder.join(LOCK)) {
            own.back(lock + 1);
        }
        self.disk = None;
        own.undo()
    }

    fn fail(&mut self, why: impl Display) -> String {
        let mut why = why.to_string();
        if let Some(cause) = self.cause.take().filter(|cause| !why.contains(cause)) {
            why = format!("{why}: {cause}");
        }
        self.undo().map_or_else(|| why.clone(), |stays| format!("{why}; {stays}"))
    }
}

impl Fresh {
    /// Takes `folder`, which must be missing or empty, for a new session that `admit` lets in there.
    pub fn start(folder: &Path, admit: Admit) -> io::Result<Fresh> {
        let folder = std::path::absolute(folder)?;
        refuse_unfinished(&folder)?;
        admit(&folder)?;
        let mut state = State { folder, disk: None, own: None, journal: None, cause: None };
        match state.begin() {
            Ok(()) => Ok(Fresh { state: Arc::new(Mutex::new(state)), admit }),
            Err(e) => Err(io::Error::new(e.kind(), state.fail(e))),
        }
    }

    /// The locked disk. Until the session exists it writes only what it makes itself; then it is an ordinary one.
    pub fn disk(&self) -> Box<dyn Disk> {
        Box::new(FreshDisk(self.state.clone()))
    }

    /// Makes the session's journal, for [`crate::JournalStore::fresh`].
    pub(crate) fn journal(&self) -> io::Result<()> {
        let mut state = lock(&self.state);
        let at = state.at(JOURNAL);
        state.journal = Some(state.own()?.create(&at)?);
        Ok(())
    }

    /// Makes the folder `name` in the session's.
    pub fn folder(&self, name: &str) -> io::Result<()> {
        let mut state = lock(&self.state);
        let at = state.at(name);
        state.own()?.folder(&at)?;
        barrier(at.parent().unwrap_or(&at))
    }

    /// Makes the file `name` in the session's folder.
    pub fn file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut state = lock(&self.state);
        let at = state.at(name);
        state.own()?.file(&at, bytes)?;
        barrier(at.parent().unwrap_or(&at))
    }

    /// What `own` made in the session's folder belongs to this attempt.
    pub fn adopt(&self, own: Own) -> io::Result<()> {
        lock(&self.state).own()?.adopt(own);
        Ok(())
    }

    /// The session exists from here on, unless this fails: then the attempt was taken back, or the error says that the
    /// session was made and that its durability is not certain.
    pub fn finish(self) -> io::Result<()> {
        let mut state = lock(&self.state);
        let mark = state.folder.join(UNFINISHED);
        // A last look above: what began there after this attempt did not see it.
        let ended = state
            .cause
            .take()
            .map_or(Ok(()), |cause| Err(io::Error::other(cause)))
            .and_then(|()| refuse_unfinished(state.folder.parent().unwrap_or(&state.folder)))
            .and_then(|()| (self.admit)(&state.folder))
            .and_then(|()| barrier(&state.folder))
            .and_then(|()| step(Step::Remove, &mark))
            .and_then(|()| fs::remove_file(&mark));
        if let Err(e) = ended {
            return Err(io::Error::new(e.kind(), state.fail(e)));
        }
        if let Some(mut own) = state.own.take() {
            own.keep();
        }
        state.journal = None;
        barrier(&state.folder).map_err(|e| {
            let folder = state.folder.display();
            io::Error::other(format!("the session in `{folder}` was made, but its durability is not certain: {e}"))
        })
    }

    /// Takes the attempt back: `why`, and what stays.
    pub fn fail(self, why: impl Display) -> String {
        lock(&self.state).fail(why)
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        lock(&self.state).undo();
    }
}

struct FreshDisk(Arc<Mutex<State>>);

impl FreshDisk {
    fn write(&self, write: impl FnOnce(&mut State) -> io::Result<()>) -> io::Result<()> {
        let mut state = lock(&self.0);
        // After a write that failed the attempt only goes back.
        if let Some(cause) = &state.cause {
            return Err(io::Error::other(cause.clone()));
        }
        let written = write(&mut state);
        if let (Err(e), true) = (&written, state.own.is_some()) {
            state.cause = Some(e.to_string());
        }
        written
    }
}

impl Disk for FreshDisk {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut state = lock(&self.0);
        let at = state.at(name);
        match &state.own {
            Some(own) if own.holds(&at).is_none() => match there(&at)? {
                true => Err(io::Error::new(ErrorKind::AlreadyExists, format!("another program made `{name}`"))),
                false => Ok(None),
            },
            _ => state.disk()?.read(name),
        }
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write(|state| {
            let at = state.at(name);
            if state.own.is_none() {
                return state.disk()?.append(name, bytes);
            }
            let journal = state.journal.as_mut().filter(|_| name == JOURNAL).ok_or(ErrorKind::Unsupported)?;
            step(Step::Write, &at)?;
            journal.write_all(bytes)
        })
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write(|state| {
            let at = state.at(name);
            match &mut state.own {
                Some(own) => own.file(&at, bytes),
                None => state.disk()?.create(name, bytes),
            }
        })
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.write(|state| match &state.own {
            Some(_) => Err(io::Error::new(ErrorKind::PermissionDenied, "a new session's journal is never cut")),
            None => state.disk()?.truncate(name, len),
        })
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.write(|state| {
            if state.own.is_some() {
                step(Step::Sync, &state.at(name))?;
            }
            state.disk()?.sync(name)
        })
    }

    fn lock(&mut self) -> io::Result<()> {
        lock(&self.0).disk()?.lock()
    }
}
